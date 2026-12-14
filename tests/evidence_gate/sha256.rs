//! A reference SHA-256 for the evidence-gate replay.
//!
//! The repository adds no dependency for this task, so the digest the Rust
//! replay compares against the Python gate is computed here. Bytes accumulate
//! in a buffer and words are encoded with explicit shifts, so block boundaries
//! and endianness stay visible rather than resting on partial-buffer indices.
//! Standard test vectors check the implementation before the replay trusts it.

/// The SHA-256 round constants.
const K: [u32; 64] = [
    0x428a_2f98,
    0x7137_4491,
    0xb5c0_fbcf,
    0xe9b5_dba5,
    0x3956_c25b,
    0x59f1_11f1,
    0x923f_82a4,
    0xab1c_5ed5,
    0xd807_aa98,
    0x1283_5b01,
    0x2431_85be,
    0x550c_7dc3,
    0x72be_5d74,
    0x80de_b1fe,
    0x9bdc_06a7,
    0xc19b_f174,
    0xe49b_69c1,
    0xefbe_4786,
    0x0fc1_9dc6,
    0x240c_a1cc,
    0x2de9_2c6f,
    0x4a74_84aa,
    0x5cb0_a9dc,
    0x76f9_88da,
    0x983e_5152,
    0xa831_c66d,
    0xb003_27c8,
    0xbf59_7fc7,
    0xc6e0_0bf3,
    0xd5a7_9147,
    0x06ca_6351,
    0x1429_2967,
    0x27b7_0a85,
    0x2e1b_2138,
    0x4d2c_6dfc,
    0x5338_0d13,
    0x650a_7354,
    0x766a_0abb,
    0x81c2_c92e,
    0x9272_2c85,
    0xa2bf_e8a1,
    0xa81a_664b,
    0xc24b_8b70,
    0xc76c_51a3,
    0xd192_e819,
    0xd699_0624,
    0xf40e_3585,
    0x106a_a070,
    0x19a4_c116,
    0x1e37_6c08,
    0x2748_774c,
    0x34b0_bcb5,
    0x391c_0cb3,
    0x4ed8_aa4a,
    0x5b9c_ca4f,
    0x682e_6ff3,
    0x748f_82ee,
    0x78a5_636f,
    0x84c8_7814,
    0x8cc7_0208,
    0x90be_fffa,
    0xa450_6ceb,
    0xbef9_a3f7,
    0xc671_78f2,
];

/// A streaming SHA-256.
pub struct Sha256 {
    /// The eight state words.
    state: [u32; 8],
    /// Bytes waiting for a full block.
    ///
    /// A `Vec` rather than a fixed buffer keeps partial-block handling free of
    /// index arithmetic: bytes are appended wholesale and whole blocks are
    /// drained.
    buffer: Vec<u8>,
    /// Total message length in bytes.
    length: u64,
}

impl Sha256 {
    /// Start a new digest.
    pub const fn new() -> Self {
        Self {
            state: [
                0x6a09_e667,
                0xbb67_ae85,
                0x3c6e_f372,
                0xa54f_f53a,
                0x510e_527f,
                0x9b05_688c,
                0x1f83_d9ab,
                0x5be0_cd19,
            ],
            buffer: Vec::new(),
            length: 0,
        }
    }

    /// Add message bytes.
    pub fn update(&mut self, data: &[u8]) {
        self.length = self.length.wrapping_add(data.len() as u64);
        self.buffer.extend_from_slice(data);
        self.compress_blocks();
    }

    /// Finish the digest and return the 32-byte result.
    pub fn finish(mut self) -> [u8; 32] {
        let bits = self.length.wrapping_mul(8);
        self.buffer.push(0x80);
        while self.buffer.len() & 63 != 56 {
            self.buffer.push(0);
        }
        self.buffer.extend_from_slice(&long_bytes(bits));
        self.compress_blocks();
        let mut digest = [0_u8; 32];
        let (slots, _) = digest.as_chunks_mut::<4>();
        for (slot, word) in slots.iter_mut().zip(self.state) {
            *slot = word_bytes(word);
        }
        digest
    }

    /// Compress every complete block held in the buffer.
    fn compress_blocks(&mut self) {
        while self.buffer.len() >= 64 {
            let block: [u8; 64] = self
                .buffer
                .drain(..64)
                .collect::<Vec<u8>>()
                .try_into()
                .expect("draining one block yields exactly 64 bytes");
            self.compress(&block);
        }
    }

    /// Compress one 64-byte block into the state.
    #[expect(
        clippy::indexing_slicing,
        reason = "the message schedule and round loop index fixed 64-word arrays with counters \
                  bounded by those arrays"
    )]
    fn compress(&mut self, block: &[u8; 64]) {
        let mut schedule = [0_u32; 64];
        let (chunks, _) = block.as_chunks::<4>();
        for (word, chunk) in schedule.iter_mut().zip(chunks) {
            *word = read_word(*chunk);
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
        let [
            mut wa,
            mut wb,
            mut wc,
            mut wd,
            mut we,
            mut wf,
            mut wg,
            mut wh,
        ] = self.state;
        for index in 0..64 {
            let sigma1 = we.rotate_right(6) ^ we.rotate_right(11) ^ we.rotate_right(25);
            let choice = (we & wf) ^ (!we & wg);
            let temp1 = wh
                .wrapping_add(sigma1)
                .wrapping_add(choice)
                .wrapping_add(K[index])
                .wrapping_add(schedule[index]);
            let sigma0 = wa.rotate_right(2) ^ wa.rotate_right(13) ^ wa.rotate_right(22);
            let majority = (wa & wb) ^ (wa & wc) ^ (wb & wc);
            let temp2 = sigma0.wrapping_add(majority);
            wh = wg;
            wg = wf;
            wf = we;
            we = wd.wrapping_add(temp1);
            wd = wc;
            wc = wb;
            wb = wa;
            wa = temp1.wrapping_add(temp2);
        }
        for (word, value) in self.state.iter_mut().zip([wa, wb, wc, wd, we, wf, wg, wh]) {
            *word = word.wrapping_add(value);
        }
    }
}

/// Encode a 32-bit word in big-endian order.
fn word_bytes(word: u32) -> [u8; 4] {
    [
        byte_at(word, 24),
        byte_at(word, 16),
        byte_at(word, 8),
        byte_at(word, 0),
    ]
}

/// Return one byte of a 32-bit word, `shift` bits from its least significant end.
fn byte_at(word: u32, shift: u32) -> u8 {
    u8::try_from((word >> shift) & 0xff).expect("a masked word fits one byte")
}

/// Encode a 64-bit word in big-endian order.
fn long_bytes(word: u64) -> [u8; 8] {
    let high = word_bytes(u32::try_from(word >> 32).expect("the high half of a u64 fits a u32"));
    let low =
        word_bytes(u32::try_from(word & 0xffff_ffff).expect("the low half of a u64 fits a u32"));
    let mut bytes = [0_u8; 8];
    for (slot, byte) in bytes.iter_mut().zip(high.into_iter().chain(low)) {
        *slot = byte;
    }
    bytes
}

/// Read a big-endian word from four bytes.
fn read_word(bytes: [u8; 4]) -> u32 {
    let [first, second, third, fourth] = bytes.map(u32::from);
    (first << 24) | (second << 16) | (third << 8) | fourth
}

/// Render bytes as lowercase hexadecimal.
pub fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;

    let mut rendered = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(rendered, "{byte:02x}").expect("writing to a String cannot fail");
    }
    rendered
}

/// Hash one message with the implementation above.
pub fn hash(message: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(message);
    hex(&hasher.finish())
}

#[cfg(test)]
mod tests {
    //! The standard vectors a fresh implementation is checked against.

    use rstest::rstest;

    use super::{Sha256, hash, hex};

    /// The implementation matches the published SHA-256 vectors.
    #[test]
    fn sha256_matches_the_standard_vectors() {
        assert_eq!(
            hash(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
            "the empty message must hash to the standard digest"
        );
        assert_eq!(
            hash(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            "the abc message must hash to the standard digest"
        );
        assert_eq!(
            hex(&[0x00, 0x0f, 0xff]),
            "000fff",
            "hexadecimal rendering must be lowercase and fixed width"
        );
    }

    /// Messages straddling the padding and block boundaries hash as published.
    #[rstest]
    #[case(55, "9f4390f8d30c2dd92ec9f095b65e2b9ae9b0a925a5258e241c9f1e910f734318")]
    #[case(56, "b35439a4ac6f0948b6d6f9e3c6af0f5f590ce20f1bde7090ef7970686ec6738a")]
    #[case(63, "7d3e74a05d7db15bce4ad9ec0658ea98e3f06eeecf16b4c6fff2da457ddc2f34")]
    #[case(64, "ffe054fe7ae0cb6dc65c3af9b61d5209f439851db43d0ba5997337df154668eb")]
    #[case(65, "635361c48bb9eab14198e76ea8ab7f1a41685d6ad62aa9146d301d4f17eb0ae0")]
    fn sha256_handles_padding_boundaries(#[case] length: usize, #[case] expected: &str) {
        let message = vec![b'a'; length];
        assert_eq!(
            hash(&message),
            expected,
            "the {length}-byte message must hash to its published digest"
        );
        let mut hasher = Sha256::new();
        let (head, tail) = message.split_at(32.min(length));
        hasher.update(head);
        hasher.update(&[]);
        hasher.update(tail);
        assert_eq!(
            hex(&hasher.finish()),
            expected,
            "streamed {length}-byte input must hash to the same digest"
        );
    }
}
