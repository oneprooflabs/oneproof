//! Proving payments and merging their proofs.

use std::collections::BTreeMap;

use rand::rngs::StdRng;
use zcash_tachyon::{
    Note, Tachygram, action,
    bundle::Plan,
    entropy::ActionEntropy,
    fee,
    stamp::proof::{App, delegation, spendable},
    value, witness,
};

use super::{
    Bytes, Error, Keys, OwnedNote, Proved, Published, Snapshot, coverage, epoch, malformed,
    proof_error, sighash, txid,
};

/// A payment waiting to be proved.
#[derive(Clone)]
pub struct Order {
    pub keys: Keys,
    pub inputs: Vec<OwnedNote>,
    pub outputs: Vec<Note>,
}

/// A payment proved once and kept in the two forms the comparison needs.
pub struct Payment {
    pub published: Published,
    pub txid: [u8; 32],
    pub sighash: [u8; 32],
}

/// Part of a block: a carrier bundle whose stamp covers `members` payments.
pub struct Partial {
    pub(super) carrier: Proved,
    actions: BTreeMap<action::Descriptor, (Tachygram, Tachygram)>,
    fees: BTreeMap<fee::Descriptor, Tachygram>,
    pub members: usize,
}

/// Prove one shielded payment and compress its standalone proof.
pub fn prove_payment(
    rng: &mut StdRng,
    app: &App<'_>,
    chain: &Snapshot,
    order: &Order,
) -> Result<(Payment, Partial), Error> {
    let pak = order.keys.pak;
    let mut spends = Vec::new();
    let mut spend_proofs = Vec::new();
    for input in &order.inputs {
        let entry = &chain.stamps[input.stamp];
        let (secret, ()) = app
            .seed(
                rng,
                delegation::NoteSeed,
                witness::note_seed(((), ()), input.note, pak),
            )
            .map_err(proof_error)?;
        let (nullifiers, ()) = app
            .fuse(
                rng,
                delegation::NullifierDerive,
                witness::nullifier_derive((*secret.data(), ()), epoch()),
                secret.clone(),
                app.bootstrap_proof().clone().carry::<()>(()),
            )
            .map_err(proof_error)?;
        let (spendable, ()) = app
            .fuse(
                rng,
                spendable::SpendableInit,
                witness::spendable_init(
                    (*nullifiers.data(), ()),
                    entry.prev,
                    &entry.tachygrams,
                    epoch(),
                ),
                nullifiers,
                app.bootstrap_proof().clone().carry::<()>(()),
            )
            .map_err(proof_error)?;
        let spans = if entry.after == chain.tip {
            vec![]
        } else {
            if chain.spanned != chain.stamps.len() {
                return Err("the chain is not linked up to its tip".into());
            }
            chain.span.iter().cloned().collect()
        };
        spends.push(action::Plan::spend(
            input.note,
            ActionEntropy::random(rng),
            value::Trapdoor::random(rng),
            |alpha| pak.ak.derive_action_public(&alpha),
        ));
        spend_proofs.push((secret, spendable, spans));
    }
    let outputs = order
        .outputs
        .iter()
        .map(|&note| {
            action::Plan::output(
                note,
                ActionEntropy::random(rng),
                value::Trapdoor::random(rng),
            )
        })
        .collect();
    let plan = Plan::new(spends, outputs, order.keys.note(rng, 0)?);
    let sighash = sighash(&plan.commitment()?);
    let signatures = plan
        .sign(rng, &sighash, &order.keys.sk.derive_auth_private())
        .map_err(proof_error)?;
    let proof = plan
        .stamp_plan(chain.tip, value::Positive::ZERO)
        .prove(rng, app, &pak, spend_proofs)
        .map_err(proof_error)?;
    let carrier = plan.assemble(signatures, proof);
    let published = publish(rng, app, &carrier)?;
    let partial = Partial {
        actions: carrier
            .actions
            .iter()
            .map(|action| (action.descriptor, action.tachygrams))
            .collect(),
        fees: BTreeMap::from([(carrier.fee, carrier.fee_auth)]),
        carrier,
        members: 1,
    };
    Ok((Payment::new(published), partial))
}

pub(super) fn publish(
    rng: &mut StdRng,
    app: &App<'_>,
    bundle: &Proved,
) -> Result<Published, Error> {
    let stamp = bundle
        .stamp
        .clone()
        .rerandomize(rng, app)
        .and_then(|stamp| stamp.compress(rng, app))
        .map_err(proof_error)?;
    // Field by field, because cloning the bundle would copy its 34 MB proof too.
    Ok(Published {
        value_balance: bundle.value_balance,
        actions: bundle.actions.clone(),
        fee: bundle.fee,
        fee_auth: bundle.fee_auth,
        binding_sig: bundle.binding_sig,
        memo: bundle.memo.clone(),
        stamp,
    })
}

/// Merge two partial blocks into one proof covering both.
pub fn merge(
    rng: &mut StdRng,
    app: &App<'_>,
    mut left: Partial,
    right: Partial,
) -> Result<Partial, Error> {
    let right_txid = txid(&right.carrier.commitment());
    left.carrier.stamp = left
        .carrier
        .stamp
        .merge(
            rng,
            app,
            (&left.actions, &left.fees),
            (right.carrier.stamp, right_txid, &right.actions, &right.fees),
        )
        .map_err(proof_error)?;
    left.actions.extend(right.actions);
    left.fees.extend(right.fees);
    left.members += right.members;
    Ok(left)
}

impl Payment {
    /// A published payment. What is signed follows from the bundle.
    fn new(published: Published) -> Self {
        let commitment = published.commitment();
        Self {
            published,
            txid: txid(&commitment),
            sighash: sighash(&commitment),
        }
    }

    pub fn read(reader: &mut &[u8]) -> Result<Self, Error> {
        Published::read(reader).map(Self::new).map_err(malformed)
    }

    pub fn write(&self, wire: &mut Vec<u8>) -> Result<(), Error> {
        self.published.write(wire).map_err(malformed)
    }

    /// Everything a node checks about this payment, using its own proof.
    pub fn verify(&self, rng: &mut StdRng, app: &App<'_>) -> Result<(), Error> {
        coverage::verify(rng, app, (&self.published, &self.sighash), &[])
    }

    pub fn bytes(&self) -> Result<Bytes, Error> {
        let mut wire = Vec::new();
        self.write(&mut wire)?;
        Ok(Bytes {
            proofs: self
                .published
                .stamp
                .proof
                .to_bytes()
                .map_err(proof_error)?
                .len(),
            total: wire.len(),
        })
    }
}
