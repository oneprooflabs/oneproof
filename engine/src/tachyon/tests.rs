use super::*;

/// One mint, two chained blocks, and the attacks a node must reject.
#[test]
fn payments_settle_across_blocks() {
    let app = &*new_app().unwrap();
    let rng = &mut new_rng();
    let (alice, bob) = (Keys::random(rng), Keys::random(rng));
    let mut chain = Chain::new();

    let minted = [alice.note(rng, 60), alice.note(rng, 40)];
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

    let to_bob = bob.note(rng, 50);
    let first = prove(
        &chain,
        &alice,
        (minted[0], stamp),
        [to_bob, alice.note(rng, 10)],
    );
    let second = prove(
        &chain,
        &alice,
        (minted[1], stamp),
        [bob.note(rng, 40), alice.note(rng, 0)],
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
        [alice.note(rng, 50), bob.note(rng, 0)],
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
        [bob.note(rng, 60), alice.note(rng, 0)],
    );
    let block = Block::seal(rng, app, again.1, &[again.0]).unwrap();
    block.verify(rng, app).unwrap();
    let error = chain.settle(&block).unwrap_err().to_string();
    assert!(error.contains("double spend"), "{error}");
}
