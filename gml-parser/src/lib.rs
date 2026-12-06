use std::collections::HashMap;

use proc_macro2_diagnostics::{Diagnostic, Level};
use syn::{
	Expr, Ident, ItemUse, Path, Token, braced,
	ext::IdentExt,
	parenthesized,
	parse::{Parse, ParseStream},
	punctuated::Punctuated,
	spanned::Spanned,
	token::{self, Brace},
};

#[derive(Debug)]
pub struct File {
	pub imports: Vec<ItemUse>,
	pub tree: Object,
}

#[derive(Debug)]
pub struct Object {
	pub path: Path,
	pub id: Option<Ident>,
	pub classes: Vec<Ident>,
	pub brace: Brace,
	pub properties: HashMap<Ident, Expr>,
	pub bindings: Vec<Binding>,
	pub signal_handlers: Vec<SignalHandler>,
	pub controllers: Vec<(Token![@], Self)>,
	pub children_with_setter: HashMap<(Token![@], Ident), Self>,
	pub children: Vec<Self>,
}

#[derive(Debug)]
pub struct Binding {
	pub target_property: Ident,
	pub invert: bool,
	pub source_object: BindingSource,
	pub source_property: Ident,
}

#[derive(Debug)]
pub enum BindingSource {
	ById(Ident),
	ByType(Path),
	Parent,
}

#[derive(Debug)]
pub struct SignalHandler {
	pub signal: Ident,
	pub args: Punctuated<Ident, Token![,]>,
	pub body: Expr,
}

impl Parse for File {
	fn parse(input: ParseStream) -> syn::Result<Self> {
		let mut imports = Vec::new();
		while input.peek(Token![use]) {
			imports.push(input.parse()?);
		}

		Ok(Self {
			imports,
			tree: input.parse()?,
		})
	}
}

impl Parse for Object {
	fn parse(input: ParseStream) -> syn::Result<Self> {
		let path = input.parse()?;

		let id = if input.peek(Token![#]) {
			input.parse::<Token![#]>()?;
			Some(input.call(Ident::parse_any)?)
		} else {
			None
		};

		let mut classes = Vec::new();
		while input.peek(Token![.]) {
			input.parse::<Token![.]>()?;
			classes.push(input.call(Ident::parse_any)?);
		}

		let inner;
		let brace = braced!(inner in input);

		let mut properties: HashMap<Ident, Expr> = HashMap::new();
		let mut bindings = Vec::new();
		let mut signal_handlers = Vec::new();
		let mut controllers = Vec::new();
		let mut children_with_setter: HashMap<(Token![@], Ident), _> = HashMap::new();
		let mut children = Vec::new();
		while !inner.is_empty() {
			if inner.peek(Ident::peek_any) && inner.peek2(Token![:]) {
				let name = inner.call(Ident::parse_any)?;
				inner.parse::<Token![:]>()?;
				let value: Expr = inner.parse()?;

				if let Some((old_name, old_value)) = properties.get_key_value(&name) {
					Diagnostic::spanned(
						&[name.span(), value.span()][..],
						Level::Warning,
						format!("property {name} specified multiple times"),
					)
					.span_note(
						&[old_name.span(), old_value.span()][..],
						"previous value here",
					)
					.emit_as_item_tokens();
				}
				properties.insert(name, value);
			} else if inner.peek(Ident::peek_any) && inner.peek2(Token![<-]) {
				let target_property = inner.call(Ident::parse_any)?;
				inner.parse::<Token![<-]>()?;
				let invert = inner.parse::<Option<Token![!]>>()?.is_some();

				let source_object = if inner.peek(Token![@]) {
					inner.parse::<Token![@]>()?;
					let source_type: Path = inner.parse()?;
					if let Some(source_type) = source_type.get_ident()
						&& source_type == "parent"
					{
						BindingSource::Parent
					} else {
						BindingSource::ByType(source_type)
					}
				} else {
					let source_id = inner.call(Ident::parse_any)?;
					BindingSource::ById(source_id)
				};
				inner.parse::<Token![.]>()?;
				let source_property = inner.call(Ident::parse_any)?;
				bindings.push(Binding {
					target_property,
					invert,
					source_object,
					source_property,
				});
			} else if inner.peek(Ident::peek_any)
				&& (inner.peek2(Token![=>]) || inner.peek2(token::Paren))
			{
				let signal = inner.call(Ident::parse_any)?;
				let args = if inner.peek(token::Paren) {
					let args;
					parenthesized!(args in inner);
					args.parse_terminated(Ident::parse, Token![,])?
				} else {
					Punctuated::new()
				};
				inner.parse::<Token![=>]>()?;
				let code = inner.parse()?;
				signal_handlers.push(SignalHandler {
					signal,
					args,
					body: code,
				});
			} else if inner.peek(Token![@]) {
				let at = inner.parse()?;
				let setter = inner.call(Ident::parse_any)?;
				let object = inner.parse()?;

				if setter == "controller" {
					controllers.push((at, object));
				} else {
					if let Some(((old_at, old_setter), _)) =
						children_with_setter.get_key_value(&(at, setter.clone()))
					{
						Diagnostic::spanned(
							&[at.span(), setter.span()][..],
							Level::Warning,
							format!("multiple children set using @{setter}"),
						)
						.span_note(
							&[old_at.span(), old_setter.span()][..],
							"previous child here",
						)
						.emit_as_item_tokens();
					}
					children_with_setter.insert((at, setter), object);
				}
			} else {
				children.push(inner.parse()?);
			}
		}

		Ok(Self {
			path,
			id,
			classes,
			brace,
			properties,
			bindings,
			signal_handlers,
			controllers,
			children_with_setter,
			children,
		})
	}
}
