#[cfg(test)]
mod tests {
    use std::ops::Deref;

    use field_accessor_as_string::FieldAccessorAsString;
    use field_accessor_as_string_trait::{FieldAccessorAsStringTrait, FieldValue, FromFieldValue};

    #[derive(Default, FieldAccessorAsString)]
    struct MyStruct {
        field1: String,
        field2: i32,
        #[allow(dead_code)]
        #[skip_field]
        field3: i32,
    }

    #[derive(Default, FieldAccessorAsString)]
    struct MyChildStruct {
        #[deref_field]
        my_struct: MyStruct,
        child_field1: String,
        child_field2: i32,
    }

    #[derive(Default, FieldAccessorAsString)]
    struct AllTypes {
        string: String,
        i64: i64,
        u64: u64,
        f64: f64,
        i32: i32,
        u32: u32,
        f32: f32,
        i16: i16,
        u16: u16,
        i8: i8,
        u8: u8,
        bool: bool,
        #[allow(dead_code)]
        array: [u8; 2],
    }

    impl Deref for MyChildStruct {
        type Target = MyStruct;

        fn deref(&self) -> &Self::Target {
            &self.my_struct
        }
    }

    #[test]
    fn test_set_fields() {
        let my_struct = MyStruct::default();

        let result = my_struct.set_field("field1", "hello");
        assert!(result.is_ok());
        assert_eq!(my_struct.field1, "hello");

        let result = my_struct.set_field("field2", "42");
        assert!(result.is_ok());
        assert_eq!(my_struct.field2, 42);

        let result = my_struct.set_field("field2", "not_a_number");
        assert!(result.is_err());
        assert_eq!(my_struct.field2, 42);

        let result = my_struct.set_field("nonexistent_field", "hello");
        assert!(result.is_err());
    }

    #[test]
    fn test_deref_set_fields() {
        let my_child_struct = MyChildStruct::default();

        let result = my_child_struct.set_field("child_field1", "hello");
        assert!(result.is_ok());
        assert_eq!(my_child_struct.child_field1, "hello");

        let result = my_child_struct.set_field("child_field2", "42");
        assert!(result.is_ok());
        assert_eq!(my_child_struct.child_field2, 42);

        let result = my_child_struct.set_field("field1", "hello");
        assert!(result.is_ok());
        assert_eq!(my_child_struct.my_struct.field1, "hello");

        let result = my_child_struct.set_field("field2", "42");
        assert!(result.is_ok());
        assert_eq!(my_child_struct.my_struct.field2, 42);

        let result = my_child_struct.set_field("field2", "not_a_number");
        assert!(result.is_err());
        assert_eq!(my_child_struct.my_struct.field2, 42);

        let result = my_child_struct.set_field("nonexistent_field", "hello");
        assert!(result.is_err());
    }

    #[test]
    fn test_get_fields() {
        let my_struct = MyStruct {
            field1: "hello".to_string(),
            field2: 42,
            field3: 43,
        };

        let result = my_struct.get_field("field1");
        assert!(result.is_ok());
        assert!(result.unwrap() == "hello");

        let result = my_struct.get_field("field2");
        assert!(result.is_ok());
        assert!(result.unwrap() == "42");

        let result = my_struct.get_field("nonexistent_field");
        assert!(result.is_err());
    }

    #[test]
    fn test_deref_get_fields() {
        let my_child_struct = MyChildStruct {
            my_struct: MyStruct {
                field1: "hello".to_string(),
                field2: 42,
                field3: 43,
            },
            child_field1: "hello".to_string(),
            child_field2: 42,
        };

        let result = my_child_struct.get_field("child_field1");
        assert!(result.is_ok());
        assert!(result.unwrap() == "hello");

        let result = my_child_struct.get_field("child_field2");
        assert!(result.is_ok());
        assert!(result.unwrap() == "42");

        let result = my_child_struct.get_field("field1");
        assert!(result.is_ok());
        assert!(result.unwrap() == "hello");

        let result = my_child_struct.get_field("field2");
        assert!(result.is_ok());
        assert!(result.unwrap() == "42");

        let result = my_child_struct.get_field("nonexistent_field");
        assert!(result.is_err());
    }

    #[test]
    fn test_is_field() {
        let my_struct = MyStruct::default();

        assert!(my_struct.is_field("field1"));
        assert!(my_struct.is_field("field2"));
        assert!(!my_struct.is_field("field3"));
        assert!(!my_struct.is_field("nonexistent_field"));
    }

    #[test]
    fn test_deref_is_field() {
        let my_child_struct = MyChildStruct::default();

        assert!(my_child_struct.is_field("child_field1"));
        assert!(my_child_struct.is_field("child_field2"));
        assert!(my_child_struct.is_field("field1"));
        assert!(my_child_struct.is_field("field2"));
        assert!(!my_child_struct.is_field("field3"));
        assert!(!my_child_struct.is_field("nonexistent_field"));
    }

    fn double(value: &i32) -> FieldValue {
        FieldValue::Integer(i64::from(*value) * 2)
    }

    #[derive(Default, FieldAccessorAsString)]
    struct Converted {
        #[deref_field]
        my_struct: MyStruct,
        #[skip_field]
        #[field_value(double)]
        hidden: i32,
        #[allow(dead_code)]
        padding: [u8; 2],
    }

    #[test]
    fn test_field_values_are_typed_and_reach_converted_fields() {
        let converted = Converted { my_struct: MyStruct { field1: "a".to_string(), field2: 3, field3: 4 }, hidden: 5, padding: [0; 2] };
        assert_eq!(converted.field_value("field1"), Some(FieldValue::Text(b"a".to_vec())));
        assert_eq!(converted.field_value("field2"), Some(FieldValue::Integer(3)));
        assert_eq!(converted.field_value("field3"), None);
        assert_eq!(converted.field_value("hidden"), Some(FieldValue::Integer(10)));
        assert!(!converted.is_field("hidden"));
        let mut names = Vec::new();
        converted.field_names(&mut names);
        assert_eq!(names, ["field1", "field2", "hidden"]);
    }

    fn set_doubled(field: *mut i32, value: &FieldValue) -> Result<(), String> {
        unsafe { field.write_volatile(i32::from_field_value(value)? * 2) };
        Ok(())
    }

    #[derive(Default, FieldAccessorAsString)]
    struct Guarded {
        #[deref_field]
        my_struct: MyStruct,
        small: u8,
        flag: bool,
        ratio: f32,
        #[read_only]
        identity: i32,
        #[field_value(double)]
        converted: i32,
        #[field_value(double)]
        #[field_set(set_doubled)]
        doubled: i32,
    }

    #[test]
    fn test_set_value_writes_flags_and_numbers_and_no_others() {
        let guarded = Guarded::default();
        let set = |name, value| guarded.set_value(name, &value);
        assert_eq!(set("small", FieldValue::Integer(200)), Some(Ok(())));
        assert_eq!(set("flag", FieldValue::Bool(true)), Some(Ok(())));
        assert_eq!(set("ratio", FieldValue::Integer(2)), Some(Ok(())));
        assert_eq!(set("doubled", FieldValue::Integer(4)), Some(Ok(())));
        assert_eq!(set("field2", FieldValue::Integer(7)), Some(Ok(())), "a field of the deref field");
        assert_eq!((guarded.small, guarded.flag, guarded.ratio, guarded.doubled, guarded.my_struct.field2), (200, true, 2.0, 8, 7));
        for (name, value) in [
            ("small", FieldValue::Integer(256)),
            ("small", FieldValue::Number(1.5)),
            ("flag", FieldValue::Integer(1)),
            ("ratio", FieldValue::Number(f64::NAN)),
            ("identity", FieldValue::Integer(1)),
            ("converted", FieldValue::Integer(1)),
            ("field1", FieldValue::Text(b"a".to_vec())),
        ] {
            assert!(set(name, value).is_some_and(|result| result.is_err()), "{name}");
        }
        assert_eq!(set("nonexistent_field", FieldValue::Nil), None);
        assert_eq!((guarded.small, guarded.identity, guarded.converted), (200, 0, 0));
    }

    #[test]
    fn test_all_types() {
        let all_types = AllTypes::default();

        assert!(all_types.is_field("string"));
        assert!(all_types.is_field("i64"));
        assert!(all_types.is_field("u64"));
        assert!(all_types.is_field("f64"));
        assert!(all_types.is_field("i32"));
        assert!(all_types.is_field("u32"));
        assert!(all_types.is_field("f32"));
        assert!(all_types.is_field("i16"));
        assert!(all_types.is_field("u16"));
        assert!(all_types.is_field("i8"));
        assert!(all_types.is_field("u8"));
        assert!(all_types.is_field("bool"));
        assert!(!all_types.is_field("array"));
    }
}
