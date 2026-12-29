//! Reads protocol-buffers messages, the form in which two stores' clients keep their records
//! (Ubisoft Connect its cache of products, Battle.net its list of what is installed): only the
//! few pieces the scanners need, so that no code has to be generated.

/// A value of a protocol-buffers field, as far as the scanners need to tell them apart.
pub(super) enum ProtoValue<'a> {
    Number(u64),
    Bytes(&'a [u8]),
    /// A fixed-width number: no scanner uses one.
    Other,
}

/// Walks the fields of one protocol-buffers message, never reading past its end.
pub(super) struct ProtoReader<'a> {
    data: &'a [u8],
    position: usize,
}

impl<'a> ProtoReader<'a> {
    pub(super) fn new(data: &'a [u8]) -> Self {
        Self { data, position: 0 }
    }

    /// The next field as (number, value). `None`: the message is over. `Some(None)`: what
    /// follows is not a well-formed field.
    pub(super) fn next_field(&mut self) -> Option<Option<(u64, ProtoValue<'a>)>> {
        if self.position >= self.data.len() {
            return None;
        }
        Some(self.read_field())
    }

    fn read_field(&mut self) -> Option<(u64, ProtoValue<'a>)> {
        let key = self.varint()?;
        let number = key >> 3;
        let value = match key & 7 {
            0 => ProtoValue::Number(self.varint()?),
            1 => {
                self.take(8)?;
                ProtoValue::Other
            }
            2 => {
                let length = usize::try_from(self.varint()?).ok()?;
                ProtoValue::Bytes(self.take(length)?)
            }
            5 => {
                self.take(4)?;
                ProtoValue::Other
            }
            _ => return None,
        };
        (number != 0).then_some((number, value))
    }

    fn varint(&mut self) -> Option<u64> {
        let mut value: u64 = 0;
        for shift in (0..64).step_by(7) {
            let byte = *self.data.get(self.position)?;
            self.position += 1;
            value |= u64::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Some(value);
            }
        }
        None
    }

    fn take(&mut self, length: usize) -> Option<&'a [u8]> {
        let end = self.position.checked_add(length)?;
        let slice = self.data.get(self.position..end)?;
        self.position = end;
        Some(slice)
    }
}

/// The fields of a message, in the order they are written. `None`: it is not well-formed.
pub(super) fn fields(message: &[u8]) -> Option<Vec<(u64, ProtoValue<'_>)>> {
    let mut reader = ProtoReader::new(message);
    std::iter::from_fn(|| reader.next_field()).collect()
}

/// Writes messages, for the tests of the scanners.
#[cfg(test)]
pub(super) mod testing {
    pub(crate) fn varint(mut value: u64) -> Vec<u8> {
        let mut out = Vec::new();
        loop {
            let byte = (value & 0x7f) as u8;
            value >>= 7;
            if value == 0 {
                out.push(byte);
                return out;
            }
            out.push(byte | 0x80);
        }
    }

    /// A field that holds text or another message.
    pub(crate) fn field(number: u8, payload: &[u8]) -> Vec<u8> {
        let mut out = vec![(number << 3) | 2];
        out.extend(varint(payload.len() as u64));
        out.extend(payload);
        out
    }

    /// A field that holds a number.
    pub(crate) fn number(field: u8, value: u64) -> Vec<u8> {
        let mut out = vec![field << 3];
        out.extend(varint(value));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::testing::{field, number};
    use super::*;

    #[test]
    fn the_fields_of_a_message_come_in_order() {
        let mut message = number(1, 300);
        message.extend(field(2, b"text"));
        // Fixed-width numbers, of eight bytes and of four, are stepped over
        message.extend([3 << 3 | 1, 0, 0, 0, 0, 0, 0, 0, 0]);
        message.extend([4 << 3 | 5, 0, 0, 0, 0]);
        message.extend(number(5, u64::MAX));
        let read = fields(&message).unwrap();
        assert_eq!(read.iter().map(|(number, _)| *number).collect::<Vec<_>>(), [1, 2, 3, 4, 5]);
        assert!(matches!(read[0].1, ProtoValue::Number(300)));
        assert!(matches!(read[1].1, ProtoValue::Bytes(b"text")));
        assert!(matches!(read[4].1, ProtoValue::Number(u64::MAX)));
        assert!(fields(b"").unwrap().is_empty());
    }

    #[test]
    fn what_is_cut_short_or_not_a_message_is_refused() {
        for broken in [
            &[0x0a, 0x05, b'a'][..],
            &[0x0a, 0x80],
            // A length no memory can hold
            &[0x0a, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x7f],
            // A number that never ends
            &[0x08, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x01],
            // Field zero, and a kind of value that does not exist
            &[0x00, 0x01],
            &[0x0f],
            b"text",
        ] {
            assert!(fields(broken).is_none(), "{broken:?}");
        }
    }
}
