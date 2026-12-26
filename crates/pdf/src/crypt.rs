//! Standard security handler (ISO 32000-1 7.6.3; ISO 32000-2 for revision 6), empty user password only.
use aes::cipher::{BlockDecrypt, BlockEncrypt, KeyInit, generic_array::GenericArray};
use md5::{Digest, Md5};

const PAD: [u8; 32] = [
    0x28, 0xBF, 0x4E, 0x5E, 0x4E, 0x75, 0x8A, 0x41, 0x64, 0x00, 0x4E, 0x56, 0xFF, 0xFA, 0x01, 0x08,
    0x2E, 0x2E, 0x00, 0xB6, 0xD0, 0x68, 0x3E, 0x80, 0x2F, 0x0C, 0xA9, 0xFE, 0x64, 0x53, 0x69, 0x7A,
];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Method {
    None,
    Rc4,
    AesV2,
    AesV3,
}

pub struct Crypt {
    key: Vec<u8>,
    pub stm: Method,
    pub str_: Method,
    pub encrypt_metadata: bool,
}

pub struct Params<'a> {
    pub r: i64,
    pub length_bits: i64,
    pub o: &'a [u8],
    pub u: &'a [u8],
    pub ue: &'a [u8],
    pub p: i64,
    pub id0: &'a [u8],
    pub encrypt_metadata: bool,
    pub stm: Method,
    pub str_: Method,
}

pub fn rc4(key: &[u8], data: &[u8]) -> Vec<u8> {
    let mut s: [u8; 256] = std::array::from_fn(|i| i as u8);
    let mut j: u8 = 0;
    if key.is_empty() {
        return data.to_vec();
    }
    for i in 0..256 {
        j = j.wrapping_add(s[i]).wrapping_add(key[i % key.len()]);
        s.swap(i, j as usize);
    }
    let (mut i, mut j) = (0u8, 0u8);
    data.iter()
        .map(|&b| {
            i = i.wrapping_add(1);
            j = j.wrapping_add(s[i as usize]);
            s.swap(i as usize, j as usize);
            b ^ s[s[i as usize].wrapping_add(s[j as usize]) as usize]
        })
        .collect()
}

fn aes_cbc_decrypt(key: &[u8], iv: &[u8], data: &[u8], unpad: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    let mut prev: [u8; 16] = iv.try_into().unwrap_or([0; 16]);
    let n = data.len() / 16 * 16;
    macro_rules! run {
        ($c:expr) => {{
            let c = $c;
            for blk in data[..n].chunks(16) {
                let mut b = GenericArray::clone_from_slice(blk);
                c.decrypt_block(&mut b);
                for k in 0..16 {
                    out.push(b[k] ^ prev[k]);
                }
                prev.copy_from_slice(blk);
            }
        }};
    }
    match key.len() {
        16 => run!(aes::Aes128::new(GenericArray::from_slice(key))),
        32 => run!(aes::Aes256::new(GenericArray::from_slice(key))),
        _ => return Vec::new(),
    }
    if unpad
        && let Some(&p) = out.last()
        && (1..=16).contains(&p)
        && out.len() >= p as usize
    {
        out.truncate(out.len() - p as usize);
    }
    out
}

fn aes128_cbc_encrypt_nopad(key: &[u8], iv: &[u8], data: &[u8]) -> Vec<u8> {
    let c = aes::Aes128::new(GenericArray::from_slice(key));
    let mut prev: [u8; 16] = iv.try_into().unwrap_or([0; 16]);
    let mut out = Vec::with_capacity(data.len());
    for blk in data.chunks(16) {
        let mut b = GenericArray::clone_from_slice(blk);
        for k in 0..16 {
            b[k] ^= prev[k];
        }
        c.encrypt_block(&mut b);
        prev.copy_from_slice(&b);
        out.extend_from_slice(&b);
    }
    out
}

/// ISO 32000-2 Algorithm 2.B (revision 6 hash).
fn hash_2b(pw: &[u8], salt: &[u8], udata: &[u8]) -> Vec<u8> {
    use sha2::{Sha256, Sha384, Sha512};
    let mut k: Vec<u8> = Sha256::digest([pw, salt, udata].concat()).to_vec();
    let mut i = 0u32;
    loop {
        let k1: Vec<u8> = [pw, &k, udata].concat().repeat(64);
        let e = aes128_cbc_encrypt_nopad(&k[..16], &k[16..32], &k1);
        let m = e[..16].iter().map(|&b| b as u32).sum::<u32>() % 3;
        k = match m {
            0 => Sha256::digest(&e).to_vec(),
            1 => Sha384::digest(&e).to_vec(),
            _ => Sha512::digest(&e).to_vec(),
        };
        i += 1;
        if i >= 64 && e.last().is_some_and(|&b| (b as u32) <= i - 32) {
            break;
        }
        if i > 1000 {
            break;
        }
    }
    k.truncate(32);
    k
}

impl Crypt {
    /// Derive the file key for the empty user password; None if a password is needed.
    pub fn new(p: &Params) -> Option<Crypt> {
        let key = if p.r >= 5 {
            if p.u.len() < 48 || p.ue.len() < 32 {
                return None;
            }
            let (vsalt, ksalt) = (&p.u[32..40], &p.u[40..48]);
            let check = if p.r == 5 {
                use sha2::Sha256;
                Sha256::digest([vsalt].concat()).to_vec()
            } else {
                hash_2b(b"", vsalt, b"")
            };
            if check[..32] != p.u[..32] {
                return None;
            }
            let ik = if p.r == 5 {
                use sha2::Sha256;
                Sha256::digest(ksalt).to_vec()
            } else {
                hash_2b(b"", ksalt, b"")
            };
            aes_cbc_decrypt(&ik, &[0u8; 16], &p.ue[..32], false)
        } else {
            let n = if p.r == 2 {
                5
            } else {
                (p.length_bits / 8).clamp(5, 16) as usize
            };
            let mut h = Md5::new();
            h.update(PAD);
            h.update(&p.o[..p.o.len().min(32)]);
            h.update((p.p as i32 as u32).to_le_bytes());
            h.update(p.id0);
            if p.r >= 4 && !p.encrypt_metadata {
                h.update([0xFF; 4]);
            }
            let mut k = h.finalize().to_vec();
            if p.r >= 3 {
                for _ in 0..50 {
                    k = Md5::digest(&k[..n]).to_vec();
                }
            }
            k.truncate(n);
            // Check the user password entry.
            let ok = if p.r == 2 {
                rc4(&k, &PAD) == p.u[..p.u.len().min(32)]
            } else {
                let mut h = Md5::new();
                h.update(PAD);
                h.update(p.id0);
                let mut x = rc4(&k, &h.finalize());
                for i in 1..=19u8 {
                    let kk: Vec<u8> = k.iter().map(|b| b ^ i).collect();
                    x = rc4(&kk, &x);
                }
                p.u.len() >= 16 && x[..16] == p.u[..16]
            };
            if !ok {
                return None;
            }
            k
        };
        Some(Crypt {
            key,
            stm: p.stm,
            str_: p.str_,
            encrypt_metadata: p.encrypt_metadata,
        })
    }

    pub fn decrypt(&self, m: Method, id: (u32, u16), data: &[u8]) -> Vec<u8> {
        match m {
            Method::None => data.to_vec(),
            Method::AesV3 => {
                if data.len() < 16 {
                    return Vec::new();
                }
                aes_cbc_decrypt(&self.key, &data[..16], &data[16..], true)
            }
            Method::Rc4 | Method::AesV2 => {
                let mut h = Md5::new();
                h.update(&self.key);
                h.update(&id.0.to_le_bytes()[..3]);
                h.update(id.1.to_le_bytes());
                if m == Method::AesV2 {
                    h.update(b"sAlT");
                }
                let k = h.finalize();
                let k = &k[..(self.key.len() + 5).min(16)];
                if m == Method::Rc4 {
                    rc4(k, data)
                } else if data.len() < 16 {
                    Vec::new()
                } else {
                    aes_cbc_decrypt(k, &data[..16], &data[16..], true)
                }
            }
        }
    }
}
