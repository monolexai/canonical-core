use crate::types::Runtime;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::{convert::Infallible, fmt, str::FromStr};

macro_rules! identifier {
    ($name:ident) => {
        #[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(String);

        impl $name {
            pub fn new(value: impl Into<String>) -> Self {
                Self(value.into())
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }
            pub fn into_string(self) -> String {
                self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str(self.as_str())
            }
        }
        impl FromStr for $name {
            type Err = Infallible;
            fn from_str(value: &str) -> Result<Self, Self::Err> {
                Ok(Self::new(value))
            }
        }
        impl From<String> for $name {
            fn from(value: String) -> Self {
                Self::new(value)
            }
        }
        impl AsRef<str> for $name {
            fn as_ref(&self) -> &str {
                self.as_str()
            }
        }
        impl Serialize for $name {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.serialize_str(self.as_str())
            }
        }
        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                String::deserialize(deserializer).map(Self::new)
            }
        }
    };
}

identifier!(RuntimeId);
identifier!(SourceFlavorId);

impl RuntimeId {
    pub fn known(&self) -> Option<Runtime> {
        Runtime::parse(self.as_str()).filter(|runtime| runtime.as_str() == self.as_str())
    }
}

impl From<Runtime> for RuntimeId {
    fn from(runtime: Runtime) -> Self {
        Self(runtime.as_str().into())
    }
}

impl PartialEq<Runtime> for RuntimeId {
    fn eq(&self, other: &Runtime) -> bool { self.known() == Some(*other) }
}

impl PartialEq<RuntimeId> for Runtime {
    fn eq(&self, other: &RuntimeId) -> bool { other == self }
}

