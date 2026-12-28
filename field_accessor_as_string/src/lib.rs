extern crate proc_macro;

use proc_macro::TokenStream;
use quote::quote;
use syn::{parse_macro_input, Data, DeriveInput, Fields};

/// `get_field`, `set_field` and `is_field` cover the fields a string parses into. `field_value` covers every named
/// field that is not `#[skip_field]`: its type must implement `ToFieldValue`, or `#[field_value(path)]` must name a
/// `fn(&FieldType) -> FieldValue`, which also brings in a skipped field. Arrays, used as padding, are left out.
#[proc_macro_derive(FieldAccessorAsString, attributes(skip_field, deref_field, field_value))]
pub fn set_fields(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    let struct_name = &input.ident;
    let fields = match input.data {
        Data::Struct(ref data) => match data.fields {
            Fields::Named(ref fields) => &fields.named,
            _ => panic!("Expected a struct with named fields"),
        },
        _ => panic!("Expected a struct"),
    };

    let mut field_names = vec![];
    let mut field_types = vec![];
    let mut deref_field_exists = false;
    let mut set_error_match = quote! {Err("Unknown field name".to_string())};
    let mut get_error_match = quote! {Err("Unknown field name".to_string())};
    let mut is_error_match = quote! {false};
    let mut value_names = vec![];
    let mut values = vec![];
    let mut value_error_match = quote! {None};
    let mut base_names = quote! {};

    for field in fields {
        let convert = match field_value_function(&field.attrs) {
            Ok(convert) => convert,
            Err(e) => return e.to_compile_error().into(),
        };
        if !is_deref(&field.attrs) && (convert.is_some() || (!should_skip(&field.attrs) && matches!(field.ty, syn::Type::Path(_)))) {
            let field_name = field.ident.as_ref().expect("Expected field name");
            value_names.push(field_name);
            values.push(match convert {
                Some(convert) => quote! {#convert(&self.#field_name)},
                None => quote! {field_accessor_as_string_trait::ToFieldValue::to_field_value(&self.#field_name)},
            });
        }
        if should_skip(&field.attrs) {
            continue;
        }
        if is_deref(&field.attrs) {
            assert!(!deref_field_exists, "Only one field can be marked as deref_field");
            let deref_field = field.ident.as_ref().expect("Expected field name");
            get_error_match = quote! {self.#deref_field.get_field(field_name)};
            set_error_match = quote! {self.#deref_field.set_field(field_name, value)};
            is_error_match = quote! {false || self.#deref_field.is_field(field_name)};
            value_error_match = quote! {self.#deref_field.field_value(field_name)};
            base_names = quote! {self.#deref_field.field_names(names);};
            deref_field_exists = true;
            continue;
        }

        let field_name = field.ident.as_ref().expect("Expected field name");
        let field_type = &field.ty;

        let syn::Type::Path(field_type_path) = &field.ty else {
            continue;
        };

        match field_type_path.path.segments.last().unwrap().ident.to_string().as_str() {
            "String" | "i64" | "u64" | "f64" | "i32" | "u32" | "f32" | "i16" | "u16" | "i8" | "u8" | "bool" => {
                field_names.push(field_name);
                field_types.push(field_type);
            }
            _ => (),
        }
    }

    let expanded = quote! {
        impl field_accessor_as_string_trait::FieldAccessorAsStringTrait for #struct_name {
            fn set_field(&self, field_name: &str, value: &str) -> Result<(), String> {
                match field_name {
                    #(stringify!(#field_names) => {
                        match value.parse() {
                            Ok(value) => {
                                let field = ::core::ptr::addr_of!(self.#field_names);
                                unsafe { field.cast_mut().write_volatile(value) };
                                Ok(())
                            },
                            Err(err) => Err(format!("Failed to parse value: {}", err)),
                        }
                    },)*
                    _ => #set_error_match,
                }
            }
            fn get_field(&self, field_name: &str) -> Result<String, String> {
                match field_name {
                    #(stringify!(#field_names) => Ok(self.#field_names.to_string()),)*
                    _ => #get_error_match,
                }
            }
            fn is_field(&self, field_name: &str) -> bool {
                match field_name {
                    #(stringify!(#field_names) => true,)*
                    _ => #is_error_match,
                }
            }
            fn field_value(&self, field_name: &str) -> Option<field_accessor_as_string_trait::FieldValue> {
                match field_name {
                    #(stringify!(#value_names) => Some(#values),)*
                    _ => #value_error_match,
                }
            }
            fn field_names(&self, names: &mut Vec<&'static str>) {
                #base_names
                names.extend_from_slice(&[#(stringify!(#value_names)),*]);
            }
        }
    };

    expanded.into()
}

fn field_value_function(attrs: &[syn::Attribute]) -> syn::Result<Option<syn::Path>> {
    attrs.iter().find(|attr| attr.path().is_ident("field_value")).map(|attr| attr.parse_args::<syn::Path>()).transpose()
}

fn should_skip(attrs: &[syn::Attribute]) -> bool {
    attrs
        .iter()
        .any(|attr| if let Some(ident) = attr.path().get_ident() { ident == "skip_field" } else { false })
}

fn is_deref(attrs: &[syn::Attribute]) -> bool {
    attrs.iter().any(|attr| {
        if let Some(ident) = attr.path().get_ident() {
            ident == "deref_field"
        } else {
            false
        }
    })
}
