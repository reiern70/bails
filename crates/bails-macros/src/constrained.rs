//! `#[derive(Constrained)]`: what the `#[validate(…)]` attributes of a struct's fields ask, for a form's fields (#1587).

use proc_macro2::TokenStream;
use quote::quote;
use syn::ext::IdentExt;
use syn::punctuated::Punctuated;
use syn::{
    Data, DeriveInput, Expr, ExprLit, Field, Fields, GenericArgument, Lit, Meta, MetaNameValue, PathArguments, Token,
    Type, parse_quote,
};

/// The numbers `validator` checks the range of.
const NUMBERS: [&str; 14] = [
    "u8", "u16", "u32", "u64", "u128", "usize", "i8", "i16", "i32", "i64", "i128", "isize", "f32", "f64",
];

pub fn expand(input: &DeriveInput) -> syn::Result<TokenStream> {
    let name = &input.ident;
    let fields = match &input.data {
        Data::Struct(data) => match &data.fields {
            Fields::Named(fields) => &fields.named,
            _ => {
                return Err(syn::Error::new_spanned(
                    name,
                    "Constrained needs a struct with named fields",
                ));
            }
        },
        _ => {
            return Err(syn::Error::new_spanned(
                name,
                "Constrained needs a struct with named fields",
            ));
        }
    };
    let mut generics = input.generics.clone();
    let mut arms = Vec::new();
    for field in fields {
        let Some(ident) = &field.ident else { continue };
        let text = ident.unraw().to_string();
        let asked = Asked::of(field)?;
        if !asked.calls.is_empty() {
            let calls = &asked.calls;
            arms.push(quote! { (#text, "") => ::bails::form::Constraint::new() #(#calls)* });
        }
        if asked.nested {
            let ty = &field.ty;
            if input.generics.type_params().next().is_some() {
                generics
                    .make_where_clause()
                    .predicates
                    .push(parse_quote! { #ty: ::bails::form::Constrained });
            }
            arms.push(quote! { (#text, inner) => <#ty as ::bails::form::Constrained>::constraint(inner) });
        }
    }
    let (impl_generics, type_generics, where_clause) = generics.split_for_impl();
    Ok(quote! {
        #[automatically_derived]
        impl #impl_generics ::bails::form::Constrained for #name #type_generics #where_clause {
            fn constraint(place: &str) -> ::bails::form::Constraint {
                let end = place.find(['.', '[']).unwrap_or(place.len());
                let (name, inner) = place.split_at(end);
                match (name, inner.strip_prefix('.').unwrap_or(inner)) {
                    #(#arms,)*
                    _ => ::bails::form::Constraint::new(),
                }
            }
        }
    })
}

/// What the attributes of a field ask: the calls that build its constraint, and whether its type asks more inside it.
#[derive(Default)]
struct Asked {
    calls: Vec<TokenStream>,
    nested: bool,
}

impl Asked {
    fn of(field: &Field) -> syn::Result<Self> {
        let mut asked = Self::default();
        let ty = without_options(&field.ty);
        for attribute in field
            .attrs
            .iter()
            .filter(|attribute| attribute.path().is_ident("validate"))
        {
            let rules = attribute.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)?;
            for rule in &rules {
                let path = rule.path();
                if path.is_ident("required") && is_on(rule) {
                    asked.calls.push(quote! { .required() });
                } else if path.is_ident("nested") {
                    asked.nested = is_on(rule);
                } else if path.is_ident("length") && is_text(ty) {
                    let bounds = bounds(rule)?;
                    if let Some(max) = bound(&bounds, &["equal", "max"])? {
                        asked.calls.push(quote! {
                            .max_length({
                                let max: u64 = #max;
                                ::core::convert::TryFrom::try_from(max).unwrap_or(usize::MAX)
                            })
                        });
                    }
                } else if path.is_ident("range") && is_number(ty) {
                    let bounds = bounds(rule)?;
                    // The browser's bounds include their value: the server alone refuses that of an exclusive one.
                    if let Some(min) = bound(&bounds, &["min", "exclusive_min"])? {
                        asked.calls.push(quote! { .min({ let min: #ty = #min; min }) });
                    }
                    if let Some(max) = bound(&bounds, &["max", "exclusive_max"])? {
                        asked.calls.push(quote! { .max({ let max: #ty = #max; max }) });
                    }
                }
            }
        }
        Ok(asked)
    }
}

/// Whether `rule` is not turned off, as `nested = false`.
fn is_on(rule: &Meta) -> bool {
    let off = |value: &Expr| matches!(value, Expr::Lit(ExprLit { lit: Lit::Bool(is), .. }) if !is.value);
    !matches!(rule, Meta::NameValue(rule) if off(&rule.value))
}

/// The arguments of `rule`: `min = 1, max = 40`.
fn bounds(rule: &Meta) -> syn::Result<Punctuated<MetaNameValue, Token![,]>> {
    rule.require_list()?.parse_args_with(Punctuated::parse_terminated)
}

/// The first of the arguments `names` there is: an expression, or, as `validator` takes it, a text that holds one.
fn bound(bounds: &Punctuated<MetaNameValue, Token![,]>, names: &[&str]) -> syn::Result<Option<Expr>> {
    let found = names
        .iter()
        .find_map(|name| bounds.iter().find(|bound| bound.path.is_ident(name)));
    found
        .map(|bound| match &bound.value {
            Expr::Lit(ExprLit {
                lit: Lit::Str(text), ..
            }) => text.parse(),
            value => Ok(value.clone()),
        })
        .transpose()
}

/// The type inside the `Option`s around it.
fn without_options(ty: &Type) -> &Type {
    if let Type::Path(path) = ty
        && let Some(last) = path.path.segments.last()
        && last.ident == "Option"
        && let PathArguments::AngleBracketed(arguments) = &last.arguments
        && let Some(GenericArgument::Type(inner)) = arguments.args.first()
    {
        return without_options(inner);
    }
    ty
}

/// Whether `ty` is a text as written: `String`, `str`, or a pointer to one, `Cow<'static, str>`.
fn is_text(ty: &Type) -> bool {
    match ty {
        Type::Reference(reference) => is_text(&reference.elem),
        Type::Path(path) => path.path.segments.last().is_some_and(|last| {
            let pointer = ["Box", "Rc", "Arc", "Cow"].iter().any(|name| last.ident == name);
            last.ident == "String"
                || last.ident == "str"
                || (pointer
                    && matches!(&last.arguments, PathArguments::AngleBracketed(arguments)
                        if arguments.args.iter().any(|argument| matches!(argument, GenericArgument::Type(ty) if is_text(ty)))))
        }),
        _ => false,
    }
}

/// Whether `ty` is a number of Rust's own, as written.
fn is_number(ty: &Type) -> bool {
    matches!(ty, Type::Path(path) if path.path.get_ident().is_some_and(|name| NUMBERS.iter().any(|number| name == number)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn code(item: &str) -> String {
        match expand(&syn::parse_str(item).unwrap()) {
            Ok(code) => code.to_string(),
            Err(error) => error.to_string(),
        }
    }

    #[test]
    fn the_attributes_of_texts_and_numbers_are_read() {
        let code = code(
            "struct Signup {
                #[validate(length(min = 1, max = \"MAX\"), email)] name: Option<String>,
                #[validate(length(max = 3))] tags: Vec<String>,
                #[validate(required(message = \"x\"), range(exclusive_min = 0.5))] price: Option<f64>,
                #[validate(nested)] r#type: Kind,
                #[validate(nested = false)] other: Kind,
                plain: u8,
            }",
        );
        assert!(code.contains("let max : u64 = MAX"), "{code}");
        assert!(!code.contains("tags"), "a list's length is no text's: {code}");
        assert!(
            code.contains(". required () . min ({ let min : f64 = 0.5 ; min })"),
            "{code}"
        );
        assert!(code.contains("(\"type\" , inner) => < Kind as"), "{code}");
        assert!(!code.contains("other") && !code.contains("plain"), "{code}");
    }

    #[test]
    fn only_a_struct_with_named_fields_is_constrained() {
        for item in ["enum Kind { A }", "struct Pair(u8, u8);"] {
            assert!(code(item).contains("a struct with named fields"), "{item}");
        }
    }
}
