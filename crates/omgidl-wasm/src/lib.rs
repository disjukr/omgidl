use js_sys::{Array, Function, Promise};
use omgidl::{analysis::Analysis, preprocessor::preprocess_async};
use serde::Serialize;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

#[wasm_bindgen]
pub struct TranslationUnit(Analysis);

fn encode(value: &impl Serialize) -> Result<JsValue, JsError> {
    serde_wasm_bindgen::to_value(value).map_err(|e| JsError::new(&e.to_string()))
}

#[wasm_bindgen]
impl TranslationUnit {
    pub async fn load(
        file: String,
        source: String,
        resolve: Function,
    ) -> Result<TranslationUnit, JsValue> {
        let pp = preprocess_async(&file, &source, |from, target, angled| {
            let call = resolve.call3(
                &JsValue::UNDEFINED,
                &from.into(),
                &target.into(),
                &angled.into(),
            );
            async move {
                let value = JsFuture::from(Promise::resolve(&call?)).await?;
                if value.is_null() || value.is_undefined() {
                    return Ok(None);
                }
                let pair: Array = value
                    .dyn_into()
                    .map_err(|_| JsError::new("Expected an include result pair"))?;
                let file = pair
                    .get(0)
                    .as_string()
                    .ok_or_else(|| JsError::new("Expected an include file ID"))?;
                let source = pair
                    .get(1)
                    .as_string()
                    .ok_or_else(|| JsError::new("Expected include source text"))?;
                Ok::<_, JsValue>(Some((file, source)))
            }
        })
        .await?;
        Ok(Self(Analysis::new(pp)))
    }

    pub fn diagnostics(&self) -> Result<JsValue, JsError> {
        encode(&self.0.diagnostics())
    }

    pub fn include_origin(&self, file: &str, offset: usize) -> Result<JsValue, JsError> {
        encode(
            &self
                .0
                .include_at(file, offset)
                .map(|include| &include.location),
        )
    }

    pub fn definition(&self, file: &str, offset: usize) -> Result<JsValue, JsError> {
        encode(&self.0.definition(file, offset))
    }

    pub fn completions(&self, file: &str, offset: usize) -> Result<JsValue, JsError> {
        encode(&self.0.completions(file, offset))
    }
}

/// Syntax-only entry point. All returned spans index the supplied source in UTF-8 bytes.
#[wasm_bindgen(js_name = parseSyntax)]
pub fn parse_syntax(source: &str) -> Result<JsValue, JsError> {
    encode(&omgidl::parse(source))
}
