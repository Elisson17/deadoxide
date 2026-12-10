//! `zombie.text.templating`: `$key$` template text substitution engine
//! (all 10 classes in `zombie.text.templating`).
use std::collections::HashMap;

/// zombie.text.templating.IReplace
pub trait IReplace {
    /// zombie.text.templating.IReplace.getString
    fn get_string(&self) -> String;
}

/// zombie.text.templating.ReplaceSingle
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReplaceSingle {
    pub value: String,
}

impl ReplaceSingle {
    pub fn new(value: impl Into<String>) -> Self {
        Self {
            value: value.into(),
        }
    }
}

impl IReplace for ReplaceSingle {
    /// zombie.text.templating.ReplaceSingle.getString
    fn get_string(&self) -> String {
        self.value.clone()
    }
}

/// zombie.text.templating.ReplaceList
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReplaceList {
    pub replacements: Vec<String>,
}

impl IReplace for ReplaceList {
    /// zombie.text.templating.ReplaceList.getString
    fn get_string(&self) -> String {
        self.replacements.first().cloned().unwrap_or_default()
    }
}

/// zombie.text.templating.IReplaceProvider
pub trait IReplaceProvider {
    /// zombie.text.templating.IReplaceProvider.hasReplacer
    fn has_replacer(&self, key: &str) -> bool;
    /// zombie.text.templating.IReplaceProvider.getReplacer
    fn get_replacer(&self, key: &str) -> Option<String>;
}

/// zombie.text.templating.ReplaceProvider
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReplaceProvider {
    pub keys: HashMap<String, String>,
}

impl ReplaceProvider {
    /// zombie.text.templating.ReplaceProvider.addKey
    pub fn add_key(&mut self, key: impl Into<String>, value: impl Into<String>) {
        self.keys
            .insert(key.into().to_ascii_lowercase(), value.into());
    }
}

impl IReplaceProvider for ReplaceProvider {
    /// zombie.text.templating.ReplaceProvider.hasReplacer
    fn has_replacer(&self, key: &str) -> bool {
        self.keys.contains_key(&key.to_ascii_lowercase())
    }

    /// zombie.text.templating.ReplaceProvider.getReplacer
    fn get_replacer(&self, key: &str) -> Option<String> {
        self.keys.get(&key.to_ascii_lowercase()).cloned()
    }
}

/// zombie.text.templating.ReplaceProviderCharacter
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReplaceProviderCharacter {
    pub base: ReplaceProvider,
}

impl ReplaceProviderCharacter {
    pub fn new(firstname: &str, lastname: &str) -> Self {
        let mut base = ReplaceProvider::default();
        base.add_key("firstname", firstname);
        base.add_key("lastname", lastname);
        Self { base }
    }
}

/// zombie.text.templating.ReplaceProviderLua
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReplaceProviderLua {
    pub base: ReplaceProvider,
}

/// zombie.text.templating.ITemplateBuilder
pub trait ITemplateBuilder {
    /// zombie.text.templating.ITemplateBuilder.Build
    fn build(&self, input: &str, provider: &dyn IReplaceProvider) -> String;
}

/// zombie.text.templating.TemplateTextBuilder
#[derive(Clone, Debug, Default)]
pub struct TemplateTextBuilder;

impl ITemplateBuilder for TemplateTextBuilder {
    /// zombie.text.templating.TemplateTextBuilder.Build
    fn build(&self, input: &str, provider: &dyn IReplaceProvider) -> String {
        let mut out = String::with_capacity(input.len());
        let mut rest = input;
        while let Some(start) = rest.find('$') {
            out.push_str(&rest[..start]);
            let after = &rest[start + 1..];
            if let Some(end) = after.find('$') {
                let key = &after[..end];
                if let Some(val) = provider.get_replacer(key) {
                    out.push_str(&val);
                } else {
                    out.push('$');
                    out.push_str(key);
                    out.push('$');
                }
                rest = &after[end + 1..];
            } else {
                out.push('$');
                rest = after;
                break;
            }
        }
        out.push_str(rest);
        out
    }
}

/// zombie.text.templating.TemplateText
pub struct TemplateText;

impl TemplateText {
    /// zombie.text.templating.TemplateText.Build
    pub fn build(input: &str, provider: &dyn IReplaceProvider) -> String {
        TemplateTextBuilder.build(input, provider)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn template_text_replaces_keys_case_insensitively() {
        let ch = ReplaceProviderCharacter::new("Taylor", "Stallworth");
        assert_eq!(
            TemplateText::build("ID: $FIRSTNAME$ $lastname$", &ch.base),
            "ID: Taylor Stallworth"
        );
        assert_eq!(ReplaceSingle::new("ok").get_string(), "ok");
    }
}
