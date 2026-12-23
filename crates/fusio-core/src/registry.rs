//! Registries: closed sets of names that are real enums everywhere (Rust, JSON, JSON Schema, CLI).

/// A name that is not in a registry, with the names that are.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unknown {kind} '{name}' (one of: {})", known.join(", "))]
pub struct UnknownName {
    pub kind: &'static str,
    pub name: String,
    pub known: Vec<&'static str>,
}

/// Define a registry: `/// doc` + `Variant = "name"`, plus `| "alias"` for other spellings that
/// text parsing (never JSON) accepts. Parsing ignores case; printing and JSON use the name.
macro_rules! registry {
    (
        $(#[doc = $enum_doc:expr])*
        $(#[derive($($derive:ident),+)])?
        $vis:vis enum $enum:ident ($kind:literal) {
            $(
                $(#[doc = $doc:expr])+
                $(#[default $($default:tt)?])?
                $variant:ident = $name:literal $(| $alias:literal)*
            ),+ $(,)?
        }
    ) => {
        $(#[doc = $enum_doc])*
        #[derive(
            Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash,
            serde::Serialize, serde::Deserialize, schemars::JsonSchema,
        )]
        $(#[derive($($derive),+)])?
        $vis enum $enum {
            $(
                $(#[doc = $doc])+
                $(#[default] $($default)?)?
                #[serde(rename = $name)]
                $variant,
            )+
        }

        impl $enum {
            /// Every entry, in order.
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];

            /// Its canonical name, as written in JSON.
            #[must_use]
            pub const fn as_str(self) -> &'static str {
                match self { $(Self::$variant => $name),+ }
            }

            /// What it is, for people.
            #[must_use]
            pub fn description(self) -> &'static str {
                match self { $(Self::$variant => concat!($($doc),+).trim()),+ }
            }
        }

        impl std::fmt::Display for $enum {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.pad(self.as_str())
            }
        }

        impl std::str::FromStr for $enum {
            type Err = $crate::registry::UnknownName;

            fn from_str(text: &str) -> Result<Self, Self::Err> {
                $(
                    if [$name $(, $alias)*].iter().any(|n| n.eq_ignore_ascii_case(text)) {
                        return Ok(Self::$variant);
                    }
                )+
                Err($crate::registry::UnknownName {
                    kind: $kind,
                    name: text.to_owned(),
                    known: Self::ALL.iter().map(|e| e.as_str()).collect(),
                })
            }
        }
    };
}
pub(crate) use registry;

#[cfg(test)]
mod tests {
    use crate::profile::{CapShape, ProfileId};

    #[test]
    fn names_round_trip_and_aliases_only_parse_as_text() {
        for shape in CapShape::ALL {
            assert_eq!(shape.to_string().parse(), Ok(*shape));
            assert_eq!(serde_json::to_value(shape).unwrap(), shape.as_str());
        }
        assert_eq!("che".parse(), Ok(ProfileId::Cherry));
        assert!(serde_json::from_str::<ProfileId>("\"CHE\"").is_err());
    }

    #[test]
    fn an_unknown_name_lists_the_known_ones() {
        let error = "round".parse::<CapShape>().unwrap_err();
        assert_eq!(
            error.to_string(),
            "unknown shape 'round' (one of: plain, convex, stepped, iso, big-enter, releg)"
        );
    }

    #[test]
    fn the_schema_is_a_closed_set_of_names() {
        let schema = schemars::schema_for!(CapShape).to_value().to_string();
        for shape in CapShape::ALL {
            assert!(schema.contains(&format!("\"{shape}\"")), "{schema}");
        }
        assert_eq!(
            CapShape::Plain.description(),
            "A rectangular cap with the row's dish."
        );
    }
}
