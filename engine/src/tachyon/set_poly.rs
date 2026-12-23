//! Set polynomials in quasi-linear time.
//!
//! A stamp commits to its tachygrams, and to its action digests, as the monic
//! polynomial with those members as roots. The library multiplies the roots in
//! one at a time, so its work grows with the square of the block. This builds
//! the same polynomial as a tree: short runs of roots the library's way, then
//! pairs of subtrees with FFTs.

use ragu::{
    Cycle as _, Polynomial, WalletRank,
    pasta::Pasta,
    pcd::pasta::baked,
    udon::{curve::Projective as _, field::Field as _, polynomial::vanishing_polynomial},
};
use zcash_tachyon::pasta::{EqAffine, Fp};

/// Up to this many roots, multiplying them in one by one beats an FFT.
const LEAF: usize = 128;

/// The Pedersen commitment to the set, equal to the library's own. Panics on
/// more roots than one stamp can cover.
pub fn commit(members: &[Fp]) -> EqAffine {
    Polynomial::<Fp, WalletRank>::from_coeffs(from_roots(members))
        .commit(Pasta::host_generators(baked()))
        .to_affine()
}

/// The coefficients of the product of every `X - root`, from the constant up.
fn from_roots(roots: &[Fp]) -> Vec<Fp> {
    if roots.len() <= LEAF {
        let mut coefficients = vec![Fp::ZERO; roots.len() + 1];
        vanishing_polynomial(Fp::as_slice(roots), Fp::as_slice_mut(&mut coefficients))
            .expect("the buffer holds every root and the leading one");
        return coefficients;
    }
    // Splitting at a power of two makes most products fill their transform.
    let (left, right) = roots.split_at(roots.len().div_ceil(2).next_power_of_two());
    let (left, right) = rayon::join(|| from_roots(left), || from_roots(right));
    multiply(left, right)
}

/// The product of two monic polynomials.
fn multiply(mut left: Vec<Fp>, mut right: Vec<Fp>) -> Vec<Fp> {
    let degree = left.len() + right.len() - 2;
    let domain = Fp::domain(degree.next_power_of_two().ilog2()).expect("a stamp's worth of roots");
    let size = domain.size();
    left.resize(size, Fp::ZERO);
    right.resize(size, Fp::ZERO);
    rayon::join(
        || ragu::fft(domain, &mut left),
        || ragu::fft(domain, &mut right),
    );
    for (left, right) in left.iter_mut().zip(&right) {
        *left *= *right;
    }
    ragu::ifft(domain, &mut left);
    // A product of exactly this degree has one coefficient too many, and the
    // transform adds it to the constant. It is always one, so moving it back is
    // cheaper than a transform of twice the size.
    if degree == size {
        left[0] -= Fp::ONE;
        left.push(Fp::ONE);
    }
    left.truncate(degree + 1);
    left
}

#[cfg(test)]
mod tests {
    use zcash_tachyon::{Tachygram, TachygramSetPoly};

    use super::*;

    fn roots(count: u64) -> Vec<Fp> {
        (2..count + 2)
            .map(|seed| Fp::from(seed).pow_u64(77))
            .collect()
    }

    #[test]
    fn the_tree_matches_the_library() {
        // Around each place where the shape of the tree or a transform changes.
        for count in [1, 2, 127, 128, 129, 255, 256, 257, 384, 385, 1_000, 4_097] {
            let roots = roots(count);
            let library: TachygramSetPoly = roots.iter().copied().map(Tachygram::from).collect();
            assert!(commit(&roots) == library.commit().into(), "{count} roots");
        }
    }

    #[test]
    fn a_full_stamp_fits() {
        let roots = roots(16_383);
        let coefficients = from_roots(&roots);
        assert_eq!(coefficients.len(), 16_384);
        assert!(coefficients.last() == Some(&Fp::ONE));
        // Evaluate at a few roots and at one point that is not a root.
        let at = |x: Fp| (coefficients.iter().rev()).fold(Fp::ZERO, |sum, c| sum * x + *c);
        for index in [0, 1, 8_191, 8_192, 16_382] {
            assert!(at(roots[index]).is_zero());
        }
        assert!(!at(Fp::ONE).is_zero());
    }

    #[test]
    fn repeated_roots_keep_their_multiplicity() {
        let mut twice = roots(200);
        twice.extend(roots(200));
        assert!(commit(&twice) != commit(&roots(200)));
        assert_eq!(from_roots(&twice).len(), 401);
    }
}
