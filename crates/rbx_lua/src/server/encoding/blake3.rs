//! BLAKE3's plain hash, from its published specification: chunks of 1024
//! bytes, joined two by two into a tree. No crate of the build has it.

const IV: [u32; 8] = [
    0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
];
const PERMUTATION: [usize; 16] = [2, 6, 3, 10, 7, 0, 4, 13, 1, 11, 12, 5, 9, 14, 15, 8];
const CHUNK_START: u32 = 1;
const CHUNK_END: u32 = 2;
const PARENT: u32 = 4;
const ROOT: u32 = 8;
const CHUNK: usize = 1024;
const BLOCK: usize = 64;

/// What one compression takes, kept until it is known whether it is the
/// tree's root.
struct Node {
    chaining: [u32; 8],
    block: [u32; 16],
    counter: u64,
    size: u32,
    flags: u32,
}

impl Node {
    fn compress(&self, flags: u32) -> [u32; 8] {
        let mut v = [0; 16];
        v[..8].copy_from_slice(&self.chaining);
        v[8..12].copy_from_slice(&IV[..4]);
        v[12] = self.counter as u32;
        v[13] = (self.counter >> 32) as u32;
        v[14] = self.size;
        v[15] = self.flags | flags;
        let mut words = self.block;
        for _ in 0..7 {
            for (i, [a, b, c, d]) in [
                [0, 4, 8, 12],
                [1, 5, 9, 13],
                [2, 6, 10, 14],
                [3, 7, 11, 15],
                [0, 5, 10, 15],
                [1, 6, 11, 12],
                [2, 7, 8, 13],
                [3, 4, 9, 14],
            ]
            .into_iter()
            .enumerate()
            {
                for (word, [turn_d, turn_b]) in
                    [(words[2 * i], [16, 12]), (words[2 * i + 1], [8, 7])]
                {
                    v[a] = v[a].wrapping_add(v[b]).wrapping_add(word);
                    v[d] = (v[d] ^ v[a]).rotate_right(turn_d);
                    v[c] = v[c].wrapping_add(v[d]);
                    v[b] = (v[b] ^ v[c]).rotate_right(turn_b);
                }
            }
            words = PERMUTATION.map(|from| words[from]);
        }
        std::array::from_fn(|i| v[i] ^ v[i + 8])
    }
}

fn chunk(input: &[u8], counter: u64) -> Node {
    let mut chaining = IV;
    let blocks = input.len().div_ceil(BLOCK).max(1);
    let mut at = 0;
    loop {
        let bytes = &input[at * BLOCK..input.len().min((at + 1) * BLOCK)];
        let mut block = [0; 16];
        for (i, byte) in bytes.iter().enumerate() {
            block[i / 4] |= u32::from(*byte) << (8 * (i % 4));
        }
        let node = Node {
            chaining,
            block,
            counter,
            size: bytes.len() as u32,
            flags: if at == 0 { CHUNK_START } else { 0 },
        };
        at += 1;
        if at == blocks {
            return Node {
                flags: node.flags | CHUNK_END,
                ..node
            };
        }
        chaining = node.compress(0);
    }
}

fn tree(input: &[u8], first: u64) -> Node {
    if input.len() <= CHUNK {
        return chunk(input, first);
    }
    // The left side holds the largest power of two of whole chunks that
    // leaves something for the right.
    let whole = (input.len() - 1) / CHUNK;
    let left = 1 << whole.ilog2();
    let (a, b) = input.split_at(left * CHUNK);
    let mut block = [0; 16];
    block[..8].copy_from_slice(&tree(a, first).compress(0));
    block[8..].copy_from_slice(&tree(b, first + left as u64).compress(0));
    Node {
        chaining: IV,
        block,
        counter: 0,
        size: BLOCK as u32,
        flags: PARENT,
    }
}

pub(super) fn hash(input: &[u8]) -> [u8; 32] {
    let words = tree(input, 0).compress(ROOT);
    std::array::from_fn(|i| words[i / 4].to_le_bytes()[i % 4])
}

#[cfg(test)]
mod tests {
    use super::hash;

    /// The specification's own vectors: `n` bytes counting 0 to 250 over
    /// and over, at the sizes where the tree changes shape.
    #[test]
    fn matches_the_published_vectors() {
        for (size, start) in [
            (0, "af1349b9f5f9a1a6a0404dea36dcc949"),
            (1, "2d3adedff11b61f14c886e35afa03673"),
            (1024, "42214739f095a406f3fc83deb889744a"),
            (1025, "d00278ae47eb27b34faecf67b4fe263f"),
            (2048, "e776b6028c7cd22a4d0ba182a8bf6220"),
            (2049, "5f4d72f40d7a5f82b15ca2b2e44b1de3"),
            (3072, "b98cb0ff3623be03326b373de6b90952"),
        ] {
            let input: Vec<u8> = (0..size).map(|i| (i % 251) as u8).collect();
            let digest: String = hash(&input).iter().map(|b| format!("{b:02x}")).collect();
            assert_eq!(&digest[..32], start, "{size} bytes");
        }
    }
}
