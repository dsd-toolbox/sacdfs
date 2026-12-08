// SPDX-License-Identifier: BSD-3-Clause
// From nfsserve 0.11.0 (Copyright (c) 2023, XetData; Copyright (c) 2025, Hugging Face), with
// sacdfs's changes: see mod.rs and this folder's LICENSE.

use std::io::{Read, Write};

use byteorder::{BigEndian, ReadBytesExt, WriteBytesExt};
pub type XDREndian = BigEndian;
use super::nfs::nfsstring;

/// See https://datatracker.ietf.org/doc/html/rfc1014
#[allow(clippy::upper_case_acronyms)]
pub trait XDR {
    fn serialize<R: Write>(&self, dest: &mut R) -> std::io::Result<()>;
    fn deserialize<R: Read>(&mut self, src: &mut R) -> std::io::Result<()>;
}

/// Serializes a basic enumeration.
/// Casts everything as u32 BigEndian
// sacdfs: this macro and the two below are not `#[macro_export]`ed: they stay inside sacdfs.
#[allow(non_camel_case_types)]
macro_rules! xdr_enum_serde {
    ($t:ident) => {
        impl XDR for $t {
            fn serialize<R: Write>(&self, dest: &mut R) -> std::io::Result<()> {
                dest.write_u32::<XDREndian>(*self as u32)
            }
            fn deserialize<R: Read>(&mut self, src: &mut R) -> std::io::Result<()> {
                let r: u32 = src.read_u32::<XDREndian>()?;
                if let Some(p) = FromPrimitive::from_u32(r) {
                    *self = p;
                } else {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::InvalidData,
                        format!("Invalid value for {}", stringify!($t)),
                    ));
                }
                Ok(())
            }
        }
    };
}

/// Serializes a bool as a 4 byte big endian integer.
impl XDR for bool {
    fn serialize<R: Write>(&self, dest: &mut R) -> std::io::Result<()> {
        let val: u32 = *self as u32;
        dest.write_u32::<XDREndian>(val)
    }
    fn deserialize<R: Read>(&mut self, src: &mut R) -> std::io::Result<()> {
        let val: u32 = src.read_u32::<XDREndian>()?;
        *self = val > 0;
        Ok(())
    }
}

/// Serializes a i32 as a 4 byte big endian integer.
impl XDR for i32 {
    fn serialize<R: Write>(&self, dest: &mut R) -> std::io::Result<()> {
        dest.write_i32::<XDREndian>(*self)
    }
    fn deserialize<R: Read>(&mut self, src: &mut R) -> std::io::Result<()> {
        *self = src.read_i32::<XDREndian>()?;
        Ok(())
    }
}

/// Serializes a i64 as a 8 byte big endian integer.
impl XDR for i64 {
    fn serialize<R: Write>(&self, dest: &mut R) -> std::io::Result<()> {
        dest.write_i64::<XDREndian>(*self)
    }
    fn deserialize<R: Read>(&mut self, src: &mut R) -> std::io::Result<()> {
        *self = src.read_i64::<XDREndian>()?;
        Ok(())
    }
}

/// Serializes a u32 as a 4 byte big endian integer.
impl XDR for u32 {
    fn serialize<R: Write>(&self, dest: &mut R) -> std::io::Result<()> {
        dest.write_u32::<XDREndian>(*self)
    }
    fn deserialize<R: Read>(&mut self, src: &mut R) -> std::io::Result<()> {
        *self = src.read_u32::<XDREndian>()?;
        Ok(())
    }
}

/// Serializes a u64 as a 8 byte big endian integer.
impl XDR for u64 {
    fn serialize<R: Write>(&self, dest: &mut R) -> std::io::Result<()> {
        dest.write_u64::<XDREndian>(*self)
    }
    fn deserialize<R: Read>(&mut self, src: &mut R) -> std::io::Result<()> {
        *self = src.read_u64::<XDREndian>()?;
        Ok(())
    }
}

impl<const N: usize> XDR for [u8; N] {
    fn serialize<R: Write>(&self, dest: &mut R) -> std::io::Result<()> {
        dest.write_all(self)
    }
    fn deserialize<R: Read>(&mut self, src: &mut R) -> std::io::Result<()> {
        src.read_exact(self)
    }
}

impl XDR for Vec<u8> {
    fn serialize<R: Write>(&self, dest: &mut R) -> std::io::Result<()> {
        assert!(self.len() < u32::MAX as usize);
        let length = self.len() as u32;
        length.serialize(dest)?;
        dest.write_all(self)?;
        // write padding
        let pad = ((4 - length % 4) % 4) as usize;
        let zeros: [u8; 4] = [0, 0, 0, 0];
        if pad > 0 {
            dest.write_all(&zeros[..pad])?;
        }
        Ok(())
    }
    fn deserialize<R: Read>(&mut self, src: &mut R) -> std::io::Result<()> {
        *self = read_opaque_bounded(src, MAX_OPAQUE)?;
        Ok(())
    }
}

/// sacdfs: the longest opaque, string or array read from the network when nothing narrower
/// applies: a whole record ([`super::rpcwire::MAX_RECORD`]) cannot hold more.
pub const MAX_OPAQUE: usize = super::rpcwire::MAX_RECORD;

fn too_long(what: &str) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::InvalidData, format!("{what} too long"))
}

/// Reads a variable-length opaque of at most `max` bytes. A longer one is an error, refused on
/// its length, before any byte is read. The bytes are taken as they arrive, never `length` of
/// them allocated up front: a 4-byte length could otherwise ask for 4 GiB.
pub fn read_opaque_bounded<R: Read>(src: &mut R, max: usize) -> std::io::Result<Vec<u8>> {
    let mut length: u32 = 0;
    length.deserialize(src)?;
    if length as usize > max {
        return Err(too_long("opaque"));
    }
    let mut v = Vec::new();
    src.by_ref().take(u64::from(length)).read_to_end(&mut v)?;
    if v.len() != length as usize {
        return Err(std::io::ErrorKind::UnexpectedEof.into());
    }
    // read padding
    let pad = ((4 - length % 4) % 4) as usize;
    let mut zeros: [u8; 4] = [0, 0, 0, 0];
    src.read_exact(&mut zeros[..pad])?;
    Ok(v)
}

/// Reads a variable-length array of at most `max` u32, refused on its count.
pub fn read_u32s_bounded<R: Read>(src: &mut R, max: usize) -> std::io::Result<Vec<u32>> {
    let mut length: u32 = 0;
    length.deserialize(src)?;
    if length as usize > max {
        return Err(too_long("array"));
    }
    let mut v = Vec::new();
    for _ in 0..length {
        let mut i = 0u32;
        i.deserialize(src)?;
        v.push(i);
    }
    Ok(v)
}

impl XDR for nfsstring {
    fn serialize<R: Write>(&self, dest: &mut R) -> std::io::Result<()> {
        self.0.serialize(dest)
    }
    fn deserialize<R: Read>(&mut self, src: &mut R) -> std::io::Result<()> {
        self.0.deserialize(src)
    }
}

impl XDR for Vec<u32> {
    fn serialize<R: Write>(&self, dest: &mut R) -> std::io::Result<()> {
        assert!(self.len() < u32::MAX as usize);
        let length = self.len() as u32;
        length.serialize(dest)?;
        for i in self {
            i.serialize(dest)?;
        }
        Ok(())
    }
    fn deserialize<R: Read>(&mut self, src: &mut R) -> std::io::Result<()> {
        *self = read_u32s_bounded(src, MAX_OPAQUE / 4)?;
        Ok(())
    }
}

#[allow(non_camel_case_types)]
macro_rules! xdr_struct {
    (
        $t:ident,
        $($element:ident),*
    ) => {
        impl XDR for $t {
            fn serialize<R: Write>(&self, dest: &mut R) -> std::io::Result<()> {
                $(self.$element.serialize(dest)?;)*
                Ok(())
            }
            fn deserialize<R: Read>(&mut self, src: &mut R) -> std::io::Result<()> {
                $(self.$element.deserialize(src)?;)*
                Ok(())
            }
        }
    };
}

/// This macro only handles XDR Unions of the form
///       union pre_op_attr switch (bool attributes_follow) {
///       case TRUE:
///            wcc_attr  attributes;
///       case FALSE:
///            void;
///       };
/// This is translated to
///       enum pre_op_attr  {
///          Void,
///          attributes(wcc_attr)
///       }
/// The serde methods can be generated with XDRBoolUnion(pre_op_attr, attributes, wcc_attr)
/// The "true" type must have the Default trait
#[allow(non_camel_case_types)]
macro_rules! xdr_bool_union {
    (
        $t:ident, $enumcase:ident, $enumtype:ty
    ) => {
        impl XDR for $t {
            fn serialize<R: Write>(&self, dest: &mut R) -> std::io::Result<()> {
                match self {
                    $t::Void => {
                        false.serialize(dest)?;
                    }
                    $t::$enumcase(v) => {
                        true.serialize(dest)?;
                        v.serialize(dest)?;
                    }
                }
                Ok(())
            }
            fn deserialize<R: Read>(&mut self, src: &mut R) -> std::io::Result<()> {
                let mut c: bool = false;
                c.deserialize(src)?;
                if c == false {
                    *self = $t::Void;
                } else {
                    let mut r = <$enumtype>::default();
                    r.deserialize(src)?;
                    *self = $t::$enumcase(r);
                }
                Ok(())
            }
        }
    };
}

pub(crate) use xdr_bool_union;
pub(crate) use xdr_enum_serde;
pub(crate) use xdr_struct;

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;

    #[test]
    fn an_opaque_longer_than_its_bound_is_refused_on_its_length() {
        // Claims 4 GiB - 1 bytes; only the length is there.
        let wire = u32::MAX.to_be_bytes();
        assert!(read_opaque_bounded(&mut wire.as_slice(), 400).is_err());
        let mut v = Vec::<u8>::new();
        assert!(v.deserialize(&mut wire.as_slice()).is_err());
        let mut v = Vec::<u32>::new();
        assert!(v.deserialize(&mut wire.as_slice()).is_err());
        assert!(v.capacity() < 1024);
    }

    #[test]
    fn an_opaque_at_its_bound_is_read_with_its_padding() {
        let mut wire = 401u32.to_be_bytes().to_vec();
        wire.extend([7u8; 401]);
        wire.extend([0u8; 3]);
        assert_eq!(read_opaque_bounded(&mut wire.as_slice(), 401).unwrap(), vec![7u8; 401]);
        assert!(read_opaque_bounded(&mut wire.as_slice(), 400).is_err());
    }

    #[test]
    fn a_short_opaque_is_an_error() {
        let mut wire = 8u32.to_be_bytes().to_vec();
        wire.extend([1u8; 3]);
        assert!(read_opaque_bounded(&mut wire.as_slice(), 400).is_err());
    }

    #[test]
    fn an_array_of_u32_is_bounded_by_its_count() {
        let mut wire = 3u32.to_be_bytes().to_vec();
        wire.extend([0u8; 12]);
        assert_eq!(read_u32s_bounded(&mut wire.as_slice(), 3).unwrap().len(), 3);
        assert!(read_u32s_bounded(&mut wire.as_slice(), 2).is_err());
    }
}
