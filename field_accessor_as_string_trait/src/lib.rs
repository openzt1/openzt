pub trait FieldAccessorAsStringTrait {
    fn set_field(&self, field_name: &str, value: &str) -> Result<(), String>;
    fn get_field(&self, field_name: &str) -> Result<String, String>;
    fn is_field(&self, field_name: &str) -> bool;
    /// The field's value with its type kept. Reaches more fields than [`get_field`](Self::get_field), which has only
    /// the ones a string can also be written to.
    fn field_value(&self, field_name: &str) -> Option<FieldValue>;
    /// Adds the names [`field_value`](Self::field_value) answers, those of the deref field first.
    fn field_names(&self, names: &mut Vec<&'static str>);
}

#[derive(Debug, Clone, PartialEq)]
pub enum FieldValue {
    Nil,
    Bool(bool),
    Integer(i64),
    Number(f64),
    /// In the encoding of whatever holds the string.
    Text(Vec<u8>),
    List(Vec<FieldValue>),
    Map(Vec<(FieldValue, FieldValue)>),
    Record(Vec<(&'static str, FieldValue)>),
}

pub trait ToFieldValue {
    fn to_field_value(&self) -> FieldValue;
}

macro_rules! to_field_value {
    ($variant:ident: $($type:ty),+) => {
        $(impl ToFieldValue for $type {
            fn to_field_value(&self) -> FieldValue {
                FieldValue::$variant((*self).into())
            }
        })+
    };
}

to_field_value!(Bool: bool);
to_field_value!(Integer: i8, i16, i32, i64, u8, u16, u32);
to_field_value!(Number: f32, f64);

impl ToFieldValue for u64 {
    fn to_field_value(&self) -> FieldValue {
        i64::try_from(*self).map_or(FieldValue::Number(*self as f64), FieldValue::Integer)
    }
}

impl ToFieldValue for String {
    fn to_field_value(&self) -> FieldValue {
        FieldValue::Text(self.clone().into_bytes())
    }
}
