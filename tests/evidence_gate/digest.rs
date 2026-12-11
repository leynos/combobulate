//! Enumerate the product, hash the canonical stream, and run the controls.
//!
//! The digest is one SHA-256 over every state's `(values, level, sorted
//! reasons)` line, in domain product order. The Python gate emits the same
//! stream from the production rules; a replay that reproduces the digest has
//! classified every state, and one that does not has disagreed somewhere the
//! digest cannot hide.
//!
//! SHA-256 is implemented here rather than added as a dependency: the
//! repository adds none for this task, and the algorithm is checked against the
//! standard test vectors before it is trusted for the replay.

use serde_json::Value;

use super::model::{Rules, parse};

/// The committed digest fixture.
const FIXTURE: &str = include_str!("../../scripts/tests/fixtures/evidence_gate_digest.json");
/// The committed rule table.
const RULES: &str = include_str!("../../scripts/tests/fixtures/evidence_gate_rules.json");

/// The SHA-256 round constants.
const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

/// A streaming SHA-256.
pub struct Sha256 {
    /// The eight state words.
    state: [u32; 8],
    /// The partial block not yet compressed.
    buffer: [u8; 64],
    /// How many bytes of `buffer` are filled.
    filled: usize,
    /// Total message length in bytes.
    length: u64,
}

impl Sha256 {
    /// Start a new digest.
    pub fn new() -> Self {
        Self {
            state: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
                0x5be0cd19,
            ],
            buffer: [0; 64],
            filled: 0,
            length: 0,
        }
    }

    /// Add message bytes.
    pub fn update(&mut self, mut data: &[u8]) {
        self.length += data.len() as u64;
        if self.filled > 0 {
            let take = (64 - self.filled).min(data.len());
            self.buffer[self.filled..self.filled + take].copy_from_slice(&data[..take]);
            self.filled += take;
            data = &data[take..];
            if self.filled == 64 {
                let block = self.buffer;
                self.compress(&block);
                self.filled = 0;
            }
        }
        while data.len() >= 64 {
            let (block, rest) = data.split_at(64);
            let mut chunk = [0_u8; 64];
            chunk.copy_from_slice(block);
            self.compress(&chunk);
            data = rest;
        }
        if !data.is_empty() {
            self.buffer[..data.len()].copy_from_slice(data);
            self.filled = data.len();
        }
    }

    /// Finish the digest and return the 32-byte result.
    pub fn finish(mut self) -> [u8; 32] {
        let bits = self.length.wrapping_mul(8);
        let mut padding = vec![0x80_u8];
        while (self.length + padding.len() as u64) % 64 != 56 {
            padding.push(0);
        }
        padding.extend_from_slice(&bits.to_be_bytes());
        self.update(&padding);
        let mut digest = [0_u8; 32];
        for (index, word) in self.state.iter().enumerate() {
            digest[index * 4..index * 4 + 4].copy_from_slice(&word.to_be_bytes());
        }
        digest
    }

    /// Compress one 64-byte block into the state.
    fn compress(&mut self, block: &[u8; 64]) {
        let mut schedule = [0_u32; 64];
        for index in 0..16 {
            schedule[index] = u32::from_be_bytes([
                block[index * 4],
                block[index * 4 + 1],
                block[index * 4 + 2],
                block[index * 4 + 3],
            ]);
        }
        for index in 16..64 {
            let first = schedule[index - 15];
            let second = schedule[index - 2];
            let sigma0 = first.rotate_right(7) ^ first.rotate_right(18) ^ (first >> 3);
            let sigma1 = second.rotate_right(17) ^ second.rotate_right(19) ^ (second >> 10);
            schedule[index] = schedule[index - 16]
                .wrapping_add(sigma0)
                .wrapping_add(schedule[index - 7])
                .wrapping_add(sigma1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.state;
        for index in 0..64 {
            let sigma1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let choice = (e & f) ^ (!e & g);
            let temp1 = h
                .wrapping_add(sigma1)
                .wrapping_add(choice)
                .wrapping_add(K[index])
                .wrapping_add(schedule[index]);
            let sigma0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let majority = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = sigma0.wrapping_add(majority);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        for (word, value) in self.state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *word = word.wrapping_add(value);
        }
    }
}

/// Render bytes as lowercase hexadecimal.
pub fn hex(bytes: &[u8]) -> String { bytes.iter().map(|byte| format!("{byte:02x}")).collect() }

/// Hash one message with the implementation above.
pub fn sha256(message: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(message);
    hex(&hasher.finish())
}

/// Return the rule table parsed from the committed fixture.
pub fn rules() -> Rules { parse(&json(RULES)) }

/// Return the committed digest fixture parsed as JSON.
pub fn fixture() -> Value { json(FIXTURE) }

/// Parse a committed JSON document.
fn json(text: &str) -> Value {
    serde_json::from_str(text).expect("the committed fixture must be valid JSON")
}

/// Return the canonical stream digest of one rule table.
pub fn digest(rules: &Rules) -> String {
    let mut hasher = Sha256::new();
    rules.for_each_state(|state| {
        let mut line = String::new();
        for (index, value) in state.iter().enumerate() {
            if index > 0 {
                line.push('|');
            }
            line.push_str(&rules.domains[index].values[*value]);
        }
        let (level, mut reasons) = rules.admit(state);
        reasons.sort_unstable();
        line.push('|');
        line.push_str(&level);
        line.push('|');
        line.push_str(&reasons.join(","));
        line.push('\n');
        hasher.update(line.as_bytes());
    });
    hex(&hasher.finish())
}

#[cfg(test)]
mod tests {
    //! The digest implementation, the replay and its negative controls.

    use super::{super::model::Rules, digest, fixture, hex, rules, sha256};

    /// The standard SHA-256 vectors a fresh implementation is checked against.
    #[test]
    fn sha256_matches_the_standard_vectors() {
        assert_eq!(
            sha256(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
            "the empty message must hash to the standard digest"
        );
        assert_eq!(
            sha256(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            "the abc message must hash to the standard digest"
        );
        assert_eq!(
            hex(&[0x00, 0x0f, 0xff]),
            "000fff",
            "hexadecimal rendering must be lowercase and fixed width"
        );
    }

    /// The replay reproduces the digest the Python gate committed.
    #[test]
    fn the_replay_reproduces_the_committed_digest() {
        let table = rules();
        let recorded = fixture();
        let computed = digest(&table);

        assert_eq!(
            recorded["states"].as_u64(),
            Some(345_600),
            "the product domain must hold 345,600 states"
        );
        assert_eq!(
            recorded["valid"].as_u64(),
            Some(86_400),
            "the validity rules must admit 86,400 states"
        );
        assert_eq!(
            table.state_count(),
            345_600,
            "the parsed product must hold every state"
        );
        assert_eq!(
            computed,
            recorded["sha256"]
                .as_str()
                .expect("the fixture records a digest"),
            "the Rust replay must reproduce the Python digest over every state"
        );
    }

    /// The fixture binds the rule table it was derived from.
    #[test]
    fn the_fixture_binds_the_rule_table() {
        assert_eq!(
            fixture()["rules_sha256"].as_str().map(str::to_owned),
            Some(sha256(include_bytes!(
                "../../scripts/tests/fixtures/evidence_gate_rules.json"
            ))),
            "a changed rule table must move the fixture's rules digest"
        );
    }

    /// Making `skipped` non-blocking must change the digest.
    #[test]
    fn a_non_blocking_skipped_outcome_changes_the_digest() {
        let mut table = rules();
        let before = digest(&table);
        for rule in &mut table.blocking {
            rule.bad.retain(|(value, _)| value != "skipped");
        }
        assert_ne!(
            digest(&table),
            before,
            "a rule that stops blocking must change the digest"
        );
    }

    /// Promoting partial bounds to `proof` must change the digest.
    #[test]
    fn a_changed_base_level_changes_the_digest() {
        let mut table = rules();
        let before = digest(&table);
        let row = table
            .base_levels
            .iter_mut()
            .find(|row| {
                row.when
                    .iter()
                    .any(|(field, value)| field == "kind" && value == "bounded")
                    && row
                        .when
                        .iter()
                        .any(|(field, value)| field == "bounds" && value == "partial")
            })
            .expect("the table must hold a bounded/partial base level");
        row.level = String::from("proof");
        assert_ne!(
            digest(&table),
            before,
            "a strengthened base level must change the digest"
        );
    }

    /// Moving the exception-active level must change the digest.
    #[test]
    fn a_changed_exception_level_changes_the_digest() {
        let mut table = rules();
        let before = digest(&table);
        table
            .exception_active
            .as_mut()
            .expect("the table must hold an exception-active verdict")
            .level = String::from("tested");
        assert_ne!(
            digest(&table),
            before,
            "an exception level that no longer restricts must change the digest"
        );
        assert_eq!(
            table.state_count(),
            345_600,
            "changing a level must not change the product domain"
        );
    }

    /// A rule table cloned but unmodified is the digest it was derived from.
    #[test]
    fn an_unmodified_clone_keeps_the_digest() {
        let table: Rules = rules();
        let clone = table.clone();
        assert_eq!(
            digest(&clone),
            digest(&table),
            "cloning a table must not change its decisions"
        );
    }
}
