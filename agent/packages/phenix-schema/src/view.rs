//! Reading a value whose Rust type is not at hand, for example to show a tool
//! call to the user. Nothing is decided from such a view: whoever acts on a
//! value decodes its type.
use crate::Schema;

/// Encoded bytes, taken apart as their schema describes them.
#[derive(Clone, Debug, PartialEq)]
pub enum View<'a> {
    Unit,
    Bool(bool),
    Signed(i128),
    Unsigned(u128),
    Float(f64),
    Text(&'a str),
    Sequence(Vec<View<'a>>),
    /// Fields in their order. An absent optional field is left out.
    Record(Vec<(String, View<'a>)>),
}

impl Schema {
    /// `None` if the bytes do not fit, or if a codec is not one of those that
    /// `phenix-graph` provides and derives.
    ///
    /// ```
    /// use phenix_schema::{Schema, View};
    /// let text = Schema {
    ///     name: "example.utf8".into(), revision: 1,
    ///     structure: "string".into(), codec: "utf8-v1".into(),
    /// };
    /// let record = Schema::record("message", &[("to", false, text)]);
    /// let bytes = [&5_u64.to_le_bytes()[..], b"haiku"].concat();
    /// let shown = View::Record(vec![("to".into(), View::Text("haiku"))]);
    /// assert_eq!(record.view(&bytes), Some(shown));
    /// assert_eq!(record.view(b"haiku"), None);
    /// ```
    pub fn view<'a>(&self, mut bytes: &'a [u8]) -> Option<View<'a>> {
        macro_rules! number {
            ($type:ty) => {
                <$type>::from_le_bytes(bytes.try_into().ok()?).into()
            };
        }
        Some(match self.codec.as_str() {
            "empty-v1" => bytes.is_empty().then_some(View::Unit)?,
            "bool-u8-v1" => match bytes {
                [0] => View::Bool(false),
                [1] => View::Bool(true),
                _ => return None,
            },
            "i8-le-v1" => View::Signed(number!(i8)),
            "i16-le-v1" => View::Signed(number!(i16)),
            "i32-le-v1" => View::Signed(number!(i32)),
            "i64-le-v1" => View::Signed(number!(i64)),
            "i128-le-v1" => View::Signed(number!(i128)),
            "u8-le-v1" => View::Unsigned(number!(u8)),
            "u16-le-v1" => View::Unsigned(number!(u16)),
            "u32-le-v1" => View::Unsigned(number!(u32)),
            "u64-le-v1" => View::Unsigned(number!(u64)),
            "u128-le-v1" => View::Unsigned(number!(u128)),
            "f32-le-v1" => View::Float(number!(f32)),
            "f64-le-v1" => View::Float(number!(f64)),
            "utf8-v1" => View::Text(std::str::from_utf8(bytes).ok()?),
            "phenix-sequence-le64-v1" => {
                let item = Self::parse(&self.structure)?;
                let mut items = Vec::new();
                while !bytes.is_empty() {
                    items.push(item.view(framed(&mut bytes)?)?);
                }
                View::Sequence(items)
            }
            "phenix-record-le64-v1" => {
                let mut fields = Vec::new();
                for (name, optional, schema) in self.fields()? {
                    let mut field = framed(&mut bytes)?;
                    if optional {
                        let (tag, rest) = field.split_first()?;
                        match tag {
                            0 if rest.is_empty() => continue,
                            1 => field = rest,
                            _ => return None,
                        }
                    }
                    fields.push((name, schema.view(field)?));
                }
                bytes.is_empty().then_some(View::Record(fields))?
            }
            _ => return None,
        })
    }

    /// The opposite of [`Schema::canonical`].
    fn parse(canonical: &str) -> Option<Self> {
        let (revision, mut rest) = canonical
            .strip_prefix("phenix-schema-v1:")?
            .split_once(';')?;
        let schema = Self {
            revision: revision.parse().ok()?,
            name: part(&mut rest)?.into(),
            structure: part(&mut rest)?.into(),
            codec: part(&mut rest)?.into(),
        };
        rest.is_empty().then_some(schema)
    }

    /// The opposite of [`Schema::record`].
    fn fields(&self) -> Option<Vec<(String, bool, Self)>> {
        let mut rest = self.structure.strip_prefix("record-v1:")?;
        let mut fields = Vec::new();
        while !rest.is_empty() {
            let name = part(&mut rest)?.to_owned();
            let optional = match rest.as_bytes().first()? {
                b'0' => false,
                b'1' => true,
                _ => return None,
            };
            rest = &rest[1..];
            fields.push((name, optional, Self::parse(part(&mut rest)?)?));
        }
        Some(fields)
    }
}

/// Take a part of a descriptor, which is its length, a colon and the text.
fn part<'a>(rest: &mut &'a str) -> Option<&'a str> {
    let (length, text) = rest.split_once(':')?;
    let (part, after) = text.split_at_checked(length.parse().ok()?)?;
    *rest = after;
    Some(part)
}

/// Take a value with its length before it.
fn framed<'a>(bytes: &mut &'a [u8]) -> Option<&'a [u8]> {
    let (length, rest) = bytes.split_first_chunk()?;
    let length = usize::try_from(u64::from_le_bytes(*length)).ok()?;
    let (value, after) = rest.split_at_checked(length)?;
    *bytes = after;
    Some(value)
}
