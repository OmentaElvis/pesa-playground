extern crate proc_macro;

use proc_macro::TokenStream;
use quote::quote;
use syn::{
    Attribute, Expr, Ident, Lit, Meta, Path, Token, Type,
    parse::{Parse, ParseStream, Result},
    parse_macro_input,
    punctuated::Punctuated,
};

struct ActionArg {
    name: Ident,
    ty: Type,
}

impl Parse for ActionArg {
    fn parse(input: ParseStream) -> Result<Self> {
        let name: Ident = input.parse()?;
        input.parse::<Token![:]>()?;
        let ty: Type = input.parse()?;
        Ok(Self { name, ty })
    }
}

struct ActionDecl {
    attrs: Vec<Attribute>,
    name: Ident,
    args: Punctuated<ActionArg, Token![,]>,
    result: Type,
    handler: Path,
}

impl Parse for ActionDecl {
    fn parse(input: ParseStream) -> Result<Self> {
        let attrs = input.call(Attribute::parse_outer)?;
        let name: Ident = input.parse()?;
        let content;
        syn::parenthesized!(content in input);
        let args = content.parse_terminated(ActionArg::parse, Token![,])?;
        input.parse::<Token![->]>()?;
        let result: Type = input.parse()?;
        input.parse::<Token![=>]>()?;
        let handler: Path = input.parse()?;
        Ok(Self {
            attrs,
            name,
            args,
            result,
            handler,
        })
    }
}

struct Actions {
    actions: Punctuated<ActionDecl, Token![,]>,
}

impl Parse for Actions {
    fn parse(input: ParseStream) -> Result<Self> {
        let actions = Punctuated::<ActionDecl, Token![,]>::parse_terminated(input)?;
        Ok(Self { actions })
    }
}

fn pascal_case(ident: &Ident) -> String {
    ident
        .to_string()
        .split('_')
        .filter(|segment| !segment.is_empty())
        .map(|segment| {
            let mut chars = segment.chars();
            match chars.next() {
                None => String::new(),
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
            }
        })
        .collect()
}

fn doc_comment(attrs: &[Attribute]) -> String {
    let mut lines = Vec::new();
    for attr in attrs {
        if !attr.path().is_ident("doc") {
            continue;
        }
        if let Meta::NameValue(meta) = &attr.meta
            && let Expr::Lit(expr_lit) = &meta.value
            && let Lit::Str(lit) = &expr_lit.lit
        {
            lines.push(lit.value().trim().to_string());
        }
    }
    lines.join(" ")
}

fn has_flag(attrs: &[Attribute], flag: &str) -> bool {
    attrs.iter().any(|attr| attr.path().is_ident(flag))
}

fn mcp_priority(attrs: &[Attribute]) -> Option<u16> {
    attrs.iter().find_map(|attr| {
        if !attr.path().is_ident("mcp_priority") {
            return None;
        }
        attr.parse_args::<syn::LitInt>()
            .ok()
            .and_then(|lit| lit.base10_parse::<u16>().ok())
    })
}

#[proc_macro]
pub fn declare_actions(input: TokenStream) -> TokenStream {
    let Actions { actions } = parse_macro_input!(input as Actions);

    let mut arg_structs = Vec::new();
    let mut dispatch_arms = Vec::new();
    let mut descriptors = Vec::new();

    for action in &actions {
        let action_name = action.name.to_string();
        let args_struct = Ident::new(
            &format!("Action{}Args", pascal_case(&action.name)),
            action.name.span(),
        );
        let arg_fields = action.args.iter().map(|arg| {
            let name = &arg.name;
            let ty = &arg.ty;
            quote! { pub #name: #ty }
        });
        let arg_names: Vec<_> = action.args.iter().map(|arg| &arg.name).collect();

        arg_structs.push(quote! {
            #[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
            #[serde(rename_all = "camelCase")]
            pub struct #args_struct {
                #(#arg_fields),*
            }
        });

        let handler = &action.handler;
        let result_type = &action.result;
        let no_context = has_flag(&action.attrs, "no_context");
        let call = if no_context {
            quote! { #handler(#(args.#arg_names),*).await }
        } else {
            quote! { #handler(ctx, #(args.#arg_names),*).await }
        };

        dispatch_arms.push(quote! {
            #action_name => {
                let args: __action_args::#args_struct = crate::decode_args(#action_name, params)?;
                let result = #call
                    .map_err(|err| crate::ActionError::handler(#action_name, err))?;
                serde_json::to_value(result).map_err(|err| {
                    crate::ActionError::Serialization {
                        action: #action_name.to_string(),
                        message: err.to_string(),
                    }
                })
            }
        });

        let description = doc_comment(&action.attrs);
        let arg_names: Vec<String> = action.args.iter().map(|arg| arg.name.to_string()).collect();
        let read_only = has_flag(&action.attrs, "read_only");
        let destructive = has_flag(&action.attrs, "destructive");
        let ui_only = has_flag(&action.attrs, "ui_only");
        let expose_rpc = !has_flag(&action.attrs, "no_rpc");
        let expose_ui = !has_flag(&action.attrs, "no_ui");
        let expose_cli = !has_flag(&action.attrs, "no_cli");
        let expose_mcp = !has_flag(&action.attrs, "no_mcp");
        let mcp_core = has_flag(&action.attrs, "mcp_core");
        let mcp_priority = mcp_priority(&action.attrs).unwrap_or(if mcp_core { 100 } else { 1000 });

        descriptors.push(quote! {
            crate::ActionDescriptor {
                name: #action_name.to_string(),
                description: #description.to_string(),
                arg_names: vec![#(#arg_names.to_string()),*],
                args_schema: serde_json::to_value(
                    schemars::schema_for!(__action_args::#args_struct)
                ).expect("failed to serialize action args schema"),
                result_schema: serde_json::to_value(
                    schemars::schema_for!(#result_type)
                ).expect("failed to serialize action result schema"),
                context_required: !#no_context,
                read_only: #read_only,
                destructive: #destructive,
                ui_only: #ui_only,
                exposures: crate::ActionExposures {
                    rpc: #expose_rpc,
                    ui: #expose_ui,
                    cli: #expose_cli,
                    mcp: #expose_mcp,
                },
                mcp_core: #mcp_core,
                mcp_priority: #mcp_priority,
            }
        });
    }

    let expanded = quote! {
        mod __action_args {
            #(#arg_structs)*
        }

        pub async fn dispatch(
            ctx: &pesa_core::AppContext,
            action: &str,
            params: serde_json::Value,
        ) -> std::result::Result<serde_json::Value, crate::ActionError> {
            match action {
                #(#dispatch_arms,)*
                _ => Err(crate::ActionError::UnknownAction(action.to_string())),
            }
        }

        pub fn describe_actions() -> Vec<crate::ActionDescriptor> {
            vec![#(#descriptors),*]
        }
    };

    TokenStream::from(expanded)
}
