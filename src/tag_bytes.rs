// SPDX-License-Identifier: GPL-3.0-or-later

//! The bytes a file ends with (its tag, and in a WAV file the chunks around it), with the cover
//! picture shared between the files that embed it (#798).
//!
//! *Why:* each track file held its own copies of the picture, up to 960 KiB each, for as long as it
//! was listed. The picture is the last thing in a tag, so the bytes are a part of the file's own,
//! the picture, and at most a pad byte.

use std::borrow::Cow;
use std::ops::Range;
use std::sync::Arc;

/// Bytes held as a part of their own, a shared picture and an end of their own.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TagBytes {
    head: Vec<u8>,
    picture: Option<Arc<Vec<u8>>>,
    end: Vec<u8>,
}

impl From<Vec<u8>> for TagBytes {
    fn from(head: Vec<u8>) -> TagBytes {
        TagBytes { head, picture: None, end: Vec::new() }
    }
}

impl TagBytes {
    /// `head`, then `picture`.
    pub fn with_picture(head: Vec<u8>, picture: Arc<Vec<u8>>) -> TagBytes {
        TagBytes { head, picture: Some(picture), end: Vec::new() }
    }

    /// These bytes between `before` and `after`.
    #[must_use]
    pub fn wrapped(&self, mut before: Vec<u8>, after: &[u8]) -> TagBytes {
        before.extend_from_slice(&self.head);
        let Some(picture) = &self.picture else {
            before.extend_from_slice(after);
            return before.into();
        };
        let end = [&self.end, after].concat();
        TagBytes { head: before, picture: Some(picture.clone()), end }
    }

    /// The parts, in order; some may be empty.
    pub fn parts(&self) -> [&[u8]; 3] {
        [&self.head, self.picture.as_ref().map_or(&[], |p| p.as_slice()), &self.end]
    }

    /// The shared picture, if there is one.
    pub fn picture(&self) -> Option<&Arc<Vec<u8>>> {
        self.picture.as_ref()
    }

    /// The length of all of it.
    pub fn len(&self) -> usize {
        self.parts().iter().map(|p| p.len()).sum()
    }

    /// Whether there are no bytes.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Heap bytes held by this value alone: all but the picture.
    pub fn own_bytes(&self) -> usize {
        self.head.capacity() + self.end.capacity()
    }

    /// Bytes `range`, clipped to what there is; copied only if they are in more than one part.
    pub fn slice(&self, range: Range<usize>) -> Cow<'_, [u8]> {
        if let Some(b) = self.head.get(range.clone()) {
            return Cow::Borrowed(b);
        }
        let mut out = Vec::with_capacity(range.end.min(self.len()).saturating_sub(range.start));
        let mut at = 0;
        for p in self.parts() {
            let clip = |x: usize| x.saturating_sub(at).min(p.len());
            out.extend_from_slice(p.get(clip(range.start)..clip(range.end)).unwrap_or(&[]));
            at += p.len();
        }
        Cow::Owned(out)
    }

    /// All of it, copied.
    pub fn to_vec(&self) -> Vec<u8> {
        self.parts().concat()
    }

    /// Copies into `out`, the bytes of a file from `offset`, those of these bytes that lie there,
    /// when they start at `at` of the file.
    pub fn put(&self, out: &mut [u8], offset: u64, mut at: u64) {
        for p in self.parts() {
            put(out, offset, p, at);
            at = at.saturating_add(p.len() as u64);
        }
    }
}

/// Copies into `out`, the bytes of a file from `offset`, those of `bytes` that lie there, when
/// `bytes` start at `at` of the file.
pub fn put(out: &mut [u8], offset: u64, bytes: &[u8], at: u64) {
    let end = offset.saturating_add(out.len() as u64);
    let (a, b) = (offset.max(at), end.min(at.saturating_add(bytes.len() as u64)));
    if a < b {
        out[(a - offset) as usize..(b - offset) as usize]
            .copy_from_slice(&bytes[(a - at) as usize..(b - at) as usize]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every range of the parts reads as the same range of the whole, and nothing around it is
    /// touched.
    #[test]
    fn every_range_is_that_of_the_whole() {
        let picture = Arc::new(b"PICTURE".to_vec());
        let shared = TagBytes::with_picture(b"head".to_vec(), picture.clone());
        assert!(Arc::ptr_eq(shared.wrapped(Vec::new(), b"").picture().unwrap(), &picture));
        for (t, whole) in [
            (TagBytes::default(), &b""[..]),
            (TagBytes::from(b"head".to_vec()), b"head"),
            (TagBytes::from(b"head".to_vec()).wrapped(b"<".to_vec(), b">"), b"<head>"),
            (shared.clone(), b"headPICTURE"),
            (shared.wrapped(b"<".to_vec(), b">"), b"<headPICTURE>"),
        ] {
            assert_eq!((t.to_vec(), t.len(), t.is_empty()), (whole.to_vec(), whole.len(), whole.is_empty()));
            for a in 0..whole.len() + 3 {
                for b in a..whole.len() + 3 {
                    let n = whole.len();
                    assert_eq!(&t.slice(a..b)[..], &whole[a.min(n)..b.min(n)], "{a}..{b}");
                    // The same bytes at 10 of a file, read from `a + 8`.
                    let mut out = vec![b'.'; b - a];
                    t.put(&mut out, a as u64 + 8, 10);
                    let file = [b"..........", whole, b"....."].concat();
                    assert_eq!(out, file[a + 8..b + 8], "{a}..{b}");
                }
            }
        }
    }
}
