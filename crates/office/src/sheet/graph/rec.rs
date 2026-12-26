//! The records of an old chart, one in the other, and what each of them says.
use crate::binary::{u16le, u32le};
use crate::xls::string;

/// One record with what stands between its begin and its end.
#[derive(Default)]
pub struct Rec {
    pub kind: u16,
    pub data: Vec<u8>,
    pub kids: Vec<Rec>,
}

impl Rec {
    pub fn all(&self, kind: u16) -> impl Iterator<Item = &Self> {
        self.kids.iter().filter(move |k| k.kind == kind)
    }
    pub fn kid(&self, kind: u16) -> Option<&Self> {
        self.all(kind).next()
    }
    /// A number of two bytes, and one of four; 0 where the record is too short.
    pub fn n(&self, at: usize) -> u16 {
        u16le(&self.data, at).unwrap_or(0)
    }
    pub fn long(&self, at: usize) -> u32 {
        u32le(&self.data, at).unwrap_or(0)
    }
    pub fn on(&self, at: usize, bit: u16) -> bool {
        self.n(at) & bit != 0
    }
    pub fn real(&self, at: usize) -> Option<f64> {
        let own = self.data.get(at..at + 8)?.try_into().ok()?;
        Some(f64::from_le_bytes(own)).filter(|v| v.is_finite())
    }
    /// What it is called: the words saved behind the reference of this kind.
    pub fn words(&self, kind: u8) -> Option<String> {
        let at = |k: &Self| k.kind == 0x1051 && k.data.first() == Some(&kind);
        let from = self.kids.iter().position(at)?;
        let own = self.kids.get(from + 1).filter(|k| k.kind == 0x100d)?;
        string(own.data.get(2..)?, true).ok()
    }
    /// The number form of the values of this kind.
    pub fn code(&self, kind: u8) -> Option<u16> {
        let own = self.all(0x1051).find(|k| k.data.first() == Some(&kind))?;
        Some(own.n(4))
    }
    /// The place it was last drawn at, as shares of the whole chart.
    pub fn place(&self, at: usize) -> Option<[f64; 4]> {
        let v = |n: usize| f64::from(self.long(at + n * 4) as i32) / 4_000.0;
        let own = [v(0), v(1), v(2), v(3)];
        let sound = own[..2].iter().all(|v| (0.0..1.0).contains(v));
        (sound && own[2] > 0.0 && own[3] > 0.0).then_some(own)
    }
}
