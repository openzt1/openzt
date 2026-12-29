extern crate proc_macro;

use proc_macro::TokenStream;
use quote::quote;
use syn::{parse_macro_input, Data, DeriveInput, Fields};

/// `get_field`, `set_field` and `is_field` cover the fields a string parses into. `field_value` covers every named
/// field that is not `#[skip_field]`: its type must implement `ToFieldValue`, or `#[field_value(path)]` must name a
/// `fn(&FieldType) -> FieldValue`, which also brings in a skipped field. Arrays, used as padding, are left out.
///
/// `set_value` writes those of the fields that are flags and numbers without a `#[field_value]`, and those with a
/// `#[field_set(path)]` naming a `fn(*mut FieldType, &FieldValue) -> Result<(), String>`. `#[read_only]` withholds a
/// field.
#[proc_macro_derive(FieldAccessorAsString, attributes(skip_field, deref_field, field_value, field_set, read_only))]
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
    let mut writes = vec![];
    let mut write_error_match = quote! {None};

    for field in fields {
        let convert = match path_attribute(&field.attrs, "field_value") {
            Ok(convert) => convert,
            Err(e) => return e.to_compile_error().into(),
        };
        let write = match path_attribute(&field.attrs, "field_set") {
            Ok(write) => write,
            Err(e) => return e.to_compile_error().into(),
        };
        if !is_deref(&field.attrs) && (convert.is_some() || (!should_skip(&field.attrs) && matches!(field.ty, syn::Type::Path(_)))) {
            let field_name = field.ident.as_ref().expect("Expected field name");
            value_names.push(field_name);
            let field_type = &field.ty;
            let address = quote! {::core::ptr::addr_of!(self.#field_name).cast_mut()};
            let writable = !field.attrs.iter().any(|attr| attr.path().is_ident("read_only"));
            writes.push(match write {
                Some(write) if writable => quote! {#write(#address, value)},
                None if writable && convert.is_none() && is_plain(field_type) => quote! {
                    <#field_type as field_accessor_as_string_trait::FromFieldValue>::from_field_value(value)
                        .map(|value| unsafe { #address.write_volatile(value) })
                },
                _ => quote! {Err("it cannot be written".to_string())},
            });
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
            let deref_type = &field.ty;
            base_names = quote! {<#deref_type as field_accessor_as_string_trait::FieldAccessorAsStringTrait>::type_field_names(names);};
            write_error_match = quote! {self.#deref_field.set_value(field_name, value)};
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
                <Self as field_accessor_as_string_trait::FieldAccessorAsStringTrait>::type_field_names(names);
            }
            fn type_field_names(names: &mut Vec<&'static str>) {
                #base_names
                names.extend_from_slice(&[#(stringify!(#value_names)),*]);
            }
            fn set_value(&self, field_name: &str, value: &field_accessor_as_string_trait::FieldValue) -> Option<Result<(), String>> {
                match field_name {
                    #(stringify!(#value_names) => Some(#writes),)*
                    _ => #write_error_match,
                }
            }
        }
    };

    expanded.into()
}

fn path_attribute(attrs: &[syn::Attribute], name: &str) -> syn::Result<Option<syn::Path>> {
    attrs.iter().find(|attr| attr.path().is_ident(name)).map(|attr| attr.parse_args::<syn::Path>()).transpose()
}

/// Whether a field's type is a flag or a number, which `set_value` writes as it is.
fn is_plain(field_type: &syn::Type) -> bool {
    const PLAIN: [&str; 11] = ["bool", "i8", "u8", "i16", "u16", "i32", "u32", "i64", "u64", "f32", "f64"];
    matches!(field_type, syn::Type::Path(path) if path.path.segments.last().is_some_and(|segment| PLAIN.contains(&segment.ident.to_string().as_str())))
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
