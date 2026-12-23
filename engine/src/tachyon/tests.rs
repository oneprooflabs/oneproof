use rayon::prelude::*;

use super::*;

/// One mint, two chained blocks, and the attacks a node must reject.
#[test]
fn payments_settle_across_blocks() {
    let app = test_app();
    let rng = &mut new_rng();
    let (alice, bob) = (Keys::random(rng), Keys::random(rng));
    let mut chain = Chain::new();

    let minted = [alice.note(rng, 60).unwrap(), alice.note(rng, 40).unwrap()];
    let stamp = chain.mint(&minted).unwrap();
    let prove = |chain: &Chain, keys: &Keys, input: (Note, usize), outputs: [Note; 2]| {
        let (note, stamp) = input;
        let order = Order {
            keys: keys.clone(),
            inputs: vec![OwnedNote { note, stamp }],
            outputs: outputs.into(),
        };
        prove_payment(&mut new_rng(), app, &chain.snapshot(), &order).unwrap()
    };

    let to_bob = bob.note(rng, 50).unwrap();
    let first = prove(
        &chain,
        &alice,
        (minted[0], stamp),
        [to_bob, alice.note(rng, 10).unwrap()],
    );
    let second = prove(
        &chain,
        &alice,
        (minted[1], stamp),
        [bob.note(rng, 40).unwrap(), alice.note(rng, 0).unwrap()],
    );
    let payments = [first.0, second.0];
    for payment in &payments {
        payment.verify(rng, app).unwrap();
    }
    let whole = merge(rng, app, first.1, second.1).unwrap();
    let mut block = Block::seal(rng, app, whole, &payments).unwrap();
    block.verify(rng, app).unwrap();
    let single = payments[0].bytes().unwrap().proofs;
    assert_eq!(block.bytes().unwrap().proofs, single);

    coverage_matches_the_library(app, &mut block);

    // Dropping a covered payment or breaking its signature fails the block.
    let adjunct = block.adjuncts.pop().unwrap();
    assert!(block.verify(rng, app).is_err());
    block.adjuncts.push((adjunct.0.clone(), adjunct.1, [7; 32]));
    assert!(block.verify(rng, app).is_err());
    *block.adjuncts.last_mut().unwrap() = adjunct;

    let settled = chain.settle(&block).unwrap();
    assert!(chain.settle(&block).is_err(), "replay");

    // The chain survives being saved and loaded between blocks.
    let mut chain = Chain::from_bytes(&chain.to_bytes()).unwrap();

    // Bob spends a note created by an aggregate, joined with nothing else.
    let next = prove(
        &chain,
        &bob,
        (to_bob, settled),
        [alice.note(rng, 50).unwrap(), bob.note(rng, 0).unwrap()],
    );
    let block = Block::seal(rng, app, next.1, &[next.0]).unwrap();
    block.verify(rng, app).unwrap();
    chain.settle(&block).unwrap();

    // Spending an older note needs the link, which is saved on its own.
    assert!(chain.needs_link(stamp));
    chain.link(rng, app).unwrap();
    let link = chain.span_to_bytes().unwrap();
    let mut chain = Chain::from_bytes(&chain.to_bytes()).unwrap();
    chain.restore_span(&link).unwrap();

    // Alice spends an old note again. The proof is valid; the chain is not fooled.
    let again = prove(
        &chain,
        &alice,
        (minted[0], stamp),
        [bob.note(rng, 60).unwrap(), alice.note(rng, 0).unwrap()],
    );
    let block = Block::seal(rng, app, again.1, &[again.0]).unwrap();
    block.verify(rng, app).unwrap();
    let error = chain.settle(&block).unwrap_err().to_string();
    assert!(error.contains("double spend"), "{error}");
}

/// The engine checks coverage with its own code, so it has to accept and refuse
/// what the library does. None of these changes touches what is signed, so every
/// refusal comes from the coverage or the proof.
fn coverage_matches_the_library(app: &App<'_>, block: &mut Block) {
    let agree = |block: &Block, valid: bool, what: &str| {
        let (bundles, signed): (Vec<_>, Vec<_>) = (block.adjuncts.iter())
            .map(|(bundle, _, sighash)| (bundle, (bundle, sighash)))
            .unzip();
        let rng = &mut new_rng();
        let ours = coverage::verify(rng, app, (&block.aggregate, &block.sighash), &signed);
        let library = (block.aggregate).verify(rng, app, &block.sighash, &bundles);
        assert_eq!((ours.is_ok(), library.is_ok()), (valid, valid), "{what}");
    };
    agree(block, true, "untouched");

    let adjunct = block.adjuncts[0].clone();
    block.adjuncts.push(adjunct.clone());
    agree(block, false, "a payment covered twice");
    block.adjuncts.truncate(1);

    let bundle = &mut block.adjuncts[0].0;
    bundle.fee_auth = bundle.actions[0].tachygrams.0;
    agree(block, false, "a repeated tachygram");
    block.adjuncts[0] = adjunct.clone();

    // The same tachygrams, so only the action digests give these away.
    let actions = &mut block.adjuncts[0].0.actions;
    let (first, second) = (actions[0].tachygrams, actions[1].tachygrams);
    (actions[0].tachygrams, actions[1].tachygrams) = (second, first);
    agree(block, false, "tachygrams moved between actions");
    block.adjuncts[0] = adjunct.clone();

    let fee = &mut block.adjuncts[0].0.fee;
    fee.v_fee = 1_u64.try_into().unwrap();
    agree(block, false, "a different fee");
    block.adjuncts[0] = adjunct;
    agree(block, true, "restored");
}

/// Nothing in a block is there for show: changing any part of it is noticed.
#[test]
fn no_byte_of_a_block_can_change() {
    const HEADER: usize = 16;
    const PROOF_SAMPLES: usize = 24;
    let app = test_app();
    let accepts = |bytes: &[u8]| {
        Block::read(&mut &bytes[..]).is_ok_and(|block| block.verify(&mut new_rng(), app).is_ok())
    };
    let block = Block::read(&mut &FIXTURE[HEADER..]).unwrap();
    let mut wire = Vec::new();
    block.write(&mut wire).unwrap();
    assert!(accepts(&wire));

    let proof = block.aggregate.stamp.proof.to_bytes().unwrap();
    let start = (wire.windows(proof.len()))
        .position(|part| part == proof)
        .unwrap();
    // Changes to the proof get as far as checking it, so try only some of them.
    let step = proof.len() / PROOF_SAMPLES;
    let missed: Vec<_> = (0..wire.len())
        .into_par_iter()
        .filter(|at| !(start..start + proof.len()).contains(at) || (at - start) % step == 0)
        .filter(|&at| {
            let mut changed = wire.clone();
            changed[at] ^= 1 << (at % 8);
            accepts(&changed)
        })
        .collect();
    assert!(missed.is_empty(), "unnoticed changes at {missed:?}");
}

/// A chain on disk is only as good as its history, so a change to any stamp has
/// to show, whether loading refuses it or the audit does.
#[test]
fn an_audit_notices_a_changed_history() {
    let (app, rng) = (test_app(), &mut new_rng());
    let keys = Keys::random(rng);
    let mint = |chain: &mut Chain| {
        let notes = [5, 6].map(|amount| keys.note(&mut new_rng(), amount).unwrap());
        chain.mint(&notes).unwrap()
    };
    let (mut chain, mut other) = (Chain::new(), Chain::new());
    for _ in 0..3 {
        mint(&mut chain);
        mint(&mut other);
    }
    chain.link(rng, app).unwrap();
    // The link may be behind the chain.
    mint(&mut chain);
    let (bytes, link) = (chain.to_bytes(), chain.span_to_bytes().unwrap());
    let mut audit = |bytes: &[u8], link: &[u8]| {
        let mut chain = Chain::from_bytes(bytes)?;
        chain.restore_span(link)?;
        chain.audit(rng, app)
    };
    audit(&bytes, &link).unwrap();

    // Each stamp is an anchor, a count and two tachygrams, of 32, 4 and 64 bytes.
    const STAMP: usize = 100;
    for at in [0, 36, STAMP, STAMP + 68, 3 * STAMP, 3 * STAMP + 36] {
        let mut changed = bytes.clone();
        changed[at] ^= 1;
        assert!(audit(&changed, &link).is_err(), "byte {at}");
    }
    let swapped = [
        &bytes[STAMP..2 * STAMP],
        &bytes[..STAMP],
        &bytes[2 * STAMP..],
    ]
    .concat();
    assert!(audit(&swapped, &link).is_err());
    let repeated = [&bytes[..], &bytes[..STAMP]].concat();
    let error = Chain::from_bytes(&repeated).err().unwrap().to_string();
    assert!(error.contains("twice"), "{error}");

    // A sound chain with another chain's link.
    let error = audit(&other.to_bytes(), &link).unwrap_err().to_string();
    assert!(error.contains("does not prove this history"), "{error}");
}
