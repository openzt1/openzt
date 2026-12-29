pub trait FieldAccessorAsStringTrait {
    fn set_field(&self, field_name: &str, value: &str) -> Result<(), String>;
    fn get_field(&self, field_name: &str) -> Result<String, String>;
    fn is_field(&self, field_name: &str) -> bool;
    /// The field's value with its type kept. Reaches more fields than [`get_field`](Self::get_field), which has only
    /// the ones a string can also be written to.
    fn field_value(&self, field_name: &str) -> Option<FieldValue>;
    /// Adds the names [`field_value`](Self::field_value) answers, those of the deref field first.
    fn field_names(&self, names: &mut Vec<&'static str>);
    /// [`field_names`](Self::field_names) without a value to ask.
    fn type_field_names(names: &mut Vec<&'static str>)
    where
        Self: Sized;
    /// Writes `value` to the field, an error when it cannot be written or does not take such a value. `None` for a name
    /// [`field_value`](Self::field_value) does not answer.
    fn set_value(&self, field_name: &str, value: &FieldValue) -> Option<Result<(), String>>;
}

/// The reverse of [`ToFieldValue`], for the types a field can be written with.
pub trait FromFieldValue: Sized {
    fn from_field_value(value: &FieldValue) -> Result<Self, String>;
}

impl FromFieldValue for bool {
    fn from_field_value(value: &FieldValue) -> Result<Self, String> {
        match value {
            FieldValue::Bool(value) => Ok(*value),
            _ => Err("expected a boolean".to_string()),
        }
    }
}

macro_rules! integer_from_field_value {
    ($($type:ty),+) => {
        $(impl FromFieldValue for $type {
            fn from_field_value(value: &FieldValue) -> Result<Self, String> {
                match value {
                    FieldValue::Integer(value) => <$type>::try_from(*value)
                        .map_err(|_| format!("{value} is not between {} and {}", <$type>::MIN, <$type>::MAX)),
                    _ => Err("expected a whole number".to_string()),
                }
            }
        })+
    };
}

integer_from_field_value!(i8, i16, i32, i64, u8, u16, u32, u64);

impl FromFieldValue for f64 {
    fn from_field_value(value: &FieldValue) -> Result<Self, String> {
        match value {
            FieldValue::Integer(value) => Ok(*value as f64),
            FieldValue::Number(value) if value.is_finite() => Ok(*value),
            _ => Err("expected a finite number".to_string()),
        }
    }
}

impl FromFieldValue for f32 {
    fn from_field_value(value: &FieldValue) -> Result<Self, String> {
        let value = f64::from_field_value(value)? as f32;
        if value.is_finite() {
            Ok(value)
        } else {
            Err("the number is too large".to_string())
        }
    }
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
