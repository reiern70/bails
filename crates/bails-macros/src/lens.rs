//! The `lens!` macro: a path into the state, turned into the two functions of a `FnLens`.
//!
//! `lens!(Order => customer.address?.street, lines[key].quantity)` is not one lens but shows the steps: a field
//! (`customer`, `.0`), through an `Option` (`?`), and to the item of a list by its key (`[key]`, with
//! `bails::Keyed`). Each step reads `c`, the reference so far, and gives the next one; a `None` on the way ends the
//! function with `None`.

use proc_macro2::{Span, TokenStream};
use quote::{format_ident, quote};
use syn::parse::{Parse, ParseStream};
use syn::{Member, Token, Type, bracketed};

/// What `lens!` reads: the state's type, `=>`, and the path.
pub struct LensInput {
    state: Type,
    steps: Vec<Step>,
}

enum Step {
    /// A field: `customer`, `.0`.
    Field(Member),
    /// Through an `Option`: `?`.
    Some,
    /// The item of a list with this key: `[key]`.
    Key(TokenStream),
}

impl Parse for LensInput {
    fn parse(input: ParseStream<'_>) -> syn::Result<Self> {
        let state: Type = input.parse()?;
        input.parse::<Token![=>]>()?;
        if input.is_empty() {
            return Err(input.error("a lens needs a path into the state: `lens!(State => customer.name)`"));
        }
        let mut steps = vec![Step::Field(input.parse()?)];
        while !input.is_empty() {
            if input.peek(Token![.]) {
                input.parse::<Token![.]>()?;
                steps.push(Step::Field(input.parse()?));
            } else if input.peek(Token![?]) {
                input.parse::<Token![?]>()?;
                steps.push(Step::Some);
            } else if input.peek(syn::token::Bracket) {
                let content;
                bracketed!(content in input);
                if content.is_empty() {
                    return Err(content.error("the key of the item goes between the brackets: `lines[key]`"));
                }
                steps.push(Step::Key(content.parse()?));
            } else {
                return Err(input.error("expected `.field`, `?` or `[key]`"));
            }
        }
        Ok(Self { state, steps })
    }
}

/// The code of the lens: the keys evaluated once, then a `FnLens` of the reading and the writing function.
pub fn expand(input: &LensInput) -> TokenStream {
    let state = &input.state;
    let place = format_ident!("place", span = Span::mixed_site());
    let item = format_ident!("item", span = Span::mixed_site());
    let mut keys = Vec::new();
    let mut reads = Vec::new();
    let mut writes = Vec::new();
    for step in &input.steps {
        match step {
            Step::Field(member) => {
                reads.push(quote! { let #place = &#place.#member; });
                writes.push(quote! { let #place = &mut #place.#member; });
            }
            Step::Some => {
                reads.push(quote! { let #place = #place.as_ref()?; });
                writes.push(quote! { let #place = #place.as_mut()?; });
            }
            Step::Key(expression) => {
                let read_key = format_ident!("key_{}", keys.len(), span = Span::mixed_site());
                let write_key = format_ident!("key_{}_mut", keys.len(), span = Span::mixed_site());
                keys.push(quote! {
                    let #read_key = (#expression);
                    let #write_key = ::core::clone::Clone::clone(&#read_key);
                });
                reads.push(quote! {
                    let #place = #place.iter().find(|#item| ::bails::Keyed::key(*#item) == #read_key)?;
                });
                writes.push(quote! {
                    let #place = #place.iter_mut().find(|#item| ::bails::Keyed::key(&**#item) == #write_key)?;
                });
            }
        }
    }
    quote! {
        {
            #(#keys)*
            ::bails::model::FnLens::new(
                move |#place: &#state| {
                    #(#reads)*
                    ::core::option::Option::Some(#place)
                },
                move |#place: &mut #state| {
                    #(#writes)*
                    ::core::option::Option::Some(#place)
                },
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> syn::Result<LensInput> {
        syn::parse_str(text)
    }

    fn error(text: &str) -> String {
        parse(text).map(|_| ()).unwrap_err().to_string()
    }

    #[test]
    fn a_path_reads_as_its_steps() {
        let input = parse("Order => customer.address?.street.0, lines[row.id].quantity").map(|_| ());
        assert!(input.is_err(), "one path only");

        let input = parse("Order => customer.address?.street.0").unwrap();
        assert_eq!(input.steps.len(), 5);
        assert!(matches!(input.steps[2], Step::Some));

        let input = parse("crate::Order<u8> => lines[row.id + 1].quantity").unwrap();
        assert!(matches!(&input.steps[1], Step::Key(key) if key.to_string() == "row . id + 1"));
    }

    #[test]
    fn a_malformed_path_is_an_error() {
        assert!(error("Order =>").contains("a lens needs a path"));
        assert!(error("Order").contains("expected `=>`"));
        assert!(error("Order => lines[]").contains("the key of the item goes between the brackets"));
        assert!(error("Order => customer name").contains("expected `.field`, `?` or `[key]`"));
        assert!(error("Order => .customer").contains("expected identifier"));
    }

    #[test]
    fn the_expansion_writes_both_functions() {
        let code = expand(&parse("Order => lines[7].quantity").unwrap()).to_string();

        assert!(code.contains("FnLens :: new"), "{code}");
        assert!(code.contains("iter () . find"), "{code}");
        assert!(code.contains("iter_mut () . find"), "{code}");
    }
}
