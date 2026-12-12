use ripemd::{Digest, Ripemd128};

/// Computes the digest used by MDict v2 for keyword index encryption.
pub fn ripemd128(input: &[u8]) -> [u8; 16] {
    Ripemd128::digest(input).into()
}
