use libp2p::PeerId;

/// The secret of a group. Who has it can read all entries of the group and add some.
#[derive(Clone)]
pub struct GroupKey([u8; 32]);

/// Shows that its sender has the group key.
pub(crate) type Proof = [u8; 32];

impl GroupKey {
    /// 64 hex characters. A word or a sentence is refused, because others could guess it.
    pub fn parse(text: &str) -> Option<GroupKey> {
        let key = blake3::Hash::from_hex(text).ok()?;
        let key = *key.as_bytes();
        let different = key.iter().collect::<std::collections::HashSet<_>>().len();
        (different >= 16).then_some(GroupKey(key)) // not 00000000...
    }

    /// The connection proves both peer ids. So nobody else can use a proof that they saw.
    pub(crate) fn proof(&self, from: &PeerId, to: &PeerId) -> Proof {
        let mut hasher = blake3::Hasher::new_keyed(&self.0);
        hasher.update(b"slicecache/peer/1");
        for id in [from, to] {
            let id = id.to_bytes();
            hasher.update(&(id.len() as u64).to_le_bytes());
            hasher.update(&id);
        }
        *hasher.finalize().as_bytes()
    }

    pub(crate) fn check(&self, proof: &[u8], from: &PeerId, to: &PeerId) -> bool {
        // The comparison of these hashes takes the same time for all values.
        let right = blake3::Hash::from_bytes(self.proof(from, to));
        proof.try_into().is_ok_and(|proof: Proof| right == proof)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f";

    #[test]
    fn only_a_long_random_key_is_taken() {
        assert!(GroupKey::parse(TEXT).is_some());
        let zeros = "0".repeat(64);
        for text in ["", "our team", &TEXT[2..], &format!("{TEXT}00"), &zeros] {
            assert!(GroupKey::parse(text).is_none(), "{text}");
        }
    }

    #[test]
    fn a_proof_is_good_for_one_sender_and_one_receiver() {
        let key = GroupKey::parse(TEXT).unwrap();
        let other = GroupKey::parse(&TEXT.replace('0', "f")).unwrap();
        let [a, b, c] = std::array::from_fn(|_| PeerId::random());
        let proof = key.proof(&a, &b);
        assert!(key.check(&proof, &a, &b));
        assert!(!key.check(&proof, &b, &a));
        assert!(!key.check(&proof, &c, &b));
        assert!(!key.check(&proof, &a, &c));
        assert!(!key.check(&proof[1..], &a, &b));
        assert!(!other.check(&proof, &a, &b));
    }
}
