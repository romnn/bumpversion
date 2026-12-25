use crate::{
    config::version::{VersionComponentConfigs, VersionComponentSpec},
    f_string::{FormatError, PythonFormatString},
};
use chrono::{Datelike as _, NaiveDate};
use indexmap::IndexMap;
use std::collections::{HashMap, HashSet};

/// Raw representation of parsed version segments.
///
/// Maps component names (e.g., "major", "minor") to their string values.
pub type RawVersion<'a> = HashMap<&'a str, &'a str>;

// #[derive(Debug, Clone, PartialEq, Eq)]
// pub struct ValuesFunction<'a> {
//     values: &'a [String],
// }
//
// impl ValuesFunction<'_> {
//     /// Return the item after ``value`` in the list
//     fn bump(&self, value: &str) -> Result<&str> {
//         let current_idx = self.values.iter().position(|v| *v == value);
//         let current_idx =
//             current_idx.ok_or_else(|| eyre::eyre!("{value:?} must be one of {:?}", self.values))?;
//         let bumped_value = self.values.get(current_idx + 1).ok_or_else(|| {
//             eyre::eyre!(
//                 "the component has already the maximum value among {:?} and cannot be bumped.",
//                 self.values
//             )
//         })?;
//         Ok(bumped_value.as_str())
//     }
// }

/// Value parsing and bumping utilities for version components.
pub mod values {
    /// Errors encountered when bumping value components.
    #[derive(thiserror::Error, Debug)]
    pub enum Error {
        /// The current value is not in the allowed list.
        #[error("{value:?} must be one of {allowed:?}")]
        InvalidValue {
            /// The value that was not found.
            value: String,
            /// The list of allowed values.
            allowed: Vec<String>,
        },
        /// The component has reached the maximum value in the list.
        #[error(
            "the component has already the maximum value among {allowed:?} and cannot be bumped"
        )]
        MaxReached {
            /// The list of allowed values.
            allowed: Vec<String>,
        },
    }

    /// Function for bumping values version components.
    #[derive(Debug)]
    pub struct ValuesFunction<'a> {
        /// Ordered list of allowed values for this component.
        pub values: &'a [String],
    }

    impl<'a> ValuesFunction<'a> {
        /// Create a new `ValuesFunction`.
        #[must_use]
        pub fn new(values: &'a [String]) -> Self {
            Self { values }
        }

        /// Return the item after ``value`` in the list.
        ///
        /// # Errors
        ///
        /// Returns [`Error::InvalidValue`] if `value` is not allowed, or [`Error::MaxReached`] if
        /// it is already the final allowed value.
        pub fn bump(&self, value: &str) -> Result<&'a str, Error> {
            let current_idx = self
                .values
                .iter()
                .position(|v| *v == value)
                .ok_or_else(|| Error::InvalidValue {
                    value: value.to_string(),
                    allowed: self.values.to_vec(),
                })?;
            let next_value = self
                .values
                .get(current_idx + 1)
                .ok_or_else(|| Error::MaxReached {
                    allowed: self.values.to_vec(),
                })?;
            Ok(next_value)
        }
    }
}

/// Numeric parsing and bumping utilities for version components.
pub mod numeric {
    /// Regex matching the first numeric substring with optional prefix/suffix.
    ///
    /// Captures named groups: `prefix`, `number`, and `suffix`.
    pub static FIRST_NUMERIC_REGEX: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| {
            #[expect(
                clippy::expect_used,
                reason = "static regex is a compile-time literal and known to be valid"
            )]
            let regex =
                regex::RegexBuilder::new(r"(?P<prefix>[^-0-9]*)(?P<number>-?\d+)(?P<suffix>.*)")
                    .build()
                    .expect("static numeric parsing regex must be valid");
            regex
        });

    /// Errors encountered when extracting or bumping numeric components.
    #[derive(thiserror::Error, Debug)]
    pub enum Error {
        /// No digit found in the version string.
        #[error("version {0:?} does not contain any digit")]
        MissingDigit(String),
        /// Prefix capture group missing from regex match.
        #[error("version {0:?} has no prefix")]
        MissingPrefix(String),
        /// Numeric capture group missing from regex match.
        #[error("version {0:?} has no number")]
        MissingNumber(String),
        /// Suffix capture group missing from regex match.
        #[error("version {0:?} has no suffix")]
        MissingSuffix(String),
        /// Failed to parse the numeric substring as an integer.
        #[error("{value:?} is not a valid number")]
        InvalidNumber {
            /// Source parse error.
            #[source]
            source: std::num::ParseIntError,
            /// The offending numeric text.
            value: String,
        },
        /// Numeric part out of valid range for the version.
        #[error("{value:?} of version {version:?} is not a valid number")]
        InvalidNumeric {
            /// Source parse error.
            #[source]
            source: std::num::ParseIntError,
            /// The full version string.
            version: String,
            /// The numeric substring.
            value: String,
        },
        /// Current numeric value is below the configured minimum.
        /// Current numeric value is below the configured minimum.
        #[error("{value:?} is lower than the first value {first_value:?} and cannot be bumped")]
        LessThanFirstValue {
            /// The minimum allowed value for the component.
            first_value: usize,
            /// The numeric value provided.
            value: usize,
        },
        /// Integer overflow or out-of-bounds during bump.
        /// Numeric bump would overflow or exceed bounds.
        #[error("version component {component:?} exceeds bounds and cannot be bumped")]
        OutOfBounds {
            /// The component value that could not be bumped.
            component: usize,
        },
        // #[error("{value:?} of version {version:?} is not a valid number")]
        // InvalidFirstfvalue {
        //     #[source]
        //     source: std::num::ParseIntError,
        //     version: String,
        //     value: String,
        // },
    }

    /// Function for bumping numeric version components.
    #[derive(Debug)]
    pub struct NumericFunction {
        /// Minimum value allowed for the numeric component.
        pub first_value: usize,
        /// Optional starting value for bumping when unspecified.
        pub optional_value: usize,
        // pub first_value: &'a str,
        // pub optional_value: &'a str,
        // pub first_value: String,
        // pub optional_value: String,
    }

    impl NumericFunction {
        /// Create a new `NumericFunction` with optional string defaults.
        ///
        /// # Arguments
        /// * `first_value` - Optional minimum value as string (defaults to 0).
        /// * `optional_value` - Optional starting bump value (defaults to `first_value`).
        ///
        /// # Errors
        /// Returns `Error::InvalidNumber` if provided defaults cannot be parsed.
        pub fn new(first_value: Option<&str>, optional_value: Option<&str>) -> Result<Self, Error> {
            // pub fn new(first_value: Option<usize>, optional_value: Option<usize>) -> Self {
            let first_value = first_value
                .map(|value| {
                    value.parse().map_err(|source| Error::InvalidNumber {
                        source,
                        value: value.to_string(),
                    })
                })
                .transpose()?
                .unwrap_or(0);

            let optional_value = optional_value
                .map(|value| {
                    value.parse().map_err(|source| Error::InvalidNumber {
                        source,
                        value: value.to_string(),
                    })
                })
                .transpose()?
                .unwrap_or(first_value);
            Ok(Self {
                first_value,
                optional_value,
            })
        }

        /// Increase the first numerical value by one
        /// Bump the first numeric component in `value` by one.
        ///
        /// Uses `FIRST_NUMERIC_REGEX` to locate a number, increments it, and reinserts.
        ///
        /// # Errors
        /// Returns `Error` variants for missing parts or overflow.
        pub fn bump(&self, value: &str) -> Result<String, Error> {
            let first_numeric = FIRST_NUMERIC_REGEX
                .captures(value)
                .ok_or_else(|| Error::MissingDigit(value.to_string()))?;

            let prefix_part = first_numeric
                .name("prefix")
                .ok_or_else(|| Error::MissingPrefix(value.to_string()))?;
            let numeric_part = first_numeric
                .name("number")
                .ok_or_else(|| Error::MissingNumber(value.to_string()))?;
            let suffix_part = first_numeric
                .name("suffix")
                .ok_or_else(|| Error::MissingSuffix(value.to_string()))?;

            let numeric_part: usize =
                numeric_part
                    .as_str()
                    .parse()
                    .map_err(|source| Error::InvalidNumeric {
                        source,
                        version: value.to_string(),
                        value: numeric_part.as_str().to_string(),
                    })?;

            // let first_value: usize = self.first_value.parse().map_err(|source| {
            //     // eyre::eyre!("first value {:?} is not a valid number", self.first_value)
            //     Error::InvalidNumeric {
            //         source,
            //         version: value.to_string(),
            //         value: self.first_value.to_string(),
            //     }
            // })?;

            if numeric_part < self.first_value {
                return Err(Error::LessThanFirstValue {
                    first_value: self.first_value,
                    value: numeric_part,
                });
            }

            let Some(bumped_numeric) = numeric_part.checked_add(1) else {
                return Err(Error::OutOfBounds {
                    component: numeric_part,
                });
            };
            Ok(format!(
                "{}{}{}",
                prefix_part.as_str(),
                bumped_numeric.to_string().as_str(),
                suffix_part.as_str()
            ))
        }
    }
}

/// A single version component, combining a value and its bump/reset specification.
///
/// Determines how the component is bumped and how dependents are reset.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Component {
    // value: String,
    value: Option<String>,
    spec: VersionComponentSpec,
    // todo: add spec here too?
    // pub func: Box<dyn BumpComponent<Error = >>, // avoid this and just dispatch in `bump()`?

    // pub func: ValuesFunction,
    // pub spec: VersionComponentSpec,

    // values: Optional[list] = None,
    // optional_value: Optional[str] = None,
    // first_value: Union[str, int, None] = None,
    // independent: bool = False,
    // always_increment: bool = False,
    // calver_format: Optional[str] = None,
    // source: Optional[str] = None,
    // value: Union[str, int, None] = None,
}

// self.func = ValuesFunction(str_values, str_optional_value, str_first_value)

impl AsRef<str> for Component {
    fn as_ref(&self) -> &str {
        self.value().unwrap_or_default()
    }
}

/// Errors that can occur when bumping a version component.
#[derive(thiserror::Error, Debug)]
pub enum BumpError {
    /// Underlying numeric bump error (e.g., missing digits, overflow).
    #[error(transparent)]
    Numeric(#[from] numeric::Error),
    /// Underlying values bump error.
    #[error(transparent)]
    Values(#[from] values::Error),
    /// Specified component name does not exist in the version.
    #[error("invalid version component {0:?}")]
    InvalidComponent(String),
}

impl Component {
    /// Create a new `Component` with an optional initial `value` and its `spec`.
    ///
    /// # Arguments
    /// * `value` - Optional current component string value.
    /// * `spec` - Component configuration (first value, dependencies, bump rules).
    #[must_use]
    pub fn new(value: Option<&str>, spec: VersionComponentSpec) -> Self {
        let mut spec = spec;

        if spec.first_value.is_none() {
            if !spec.values.is_empty() {
                spec.first_value = spec.values.first().cloned();
            } else if spec.calver_format.is_none() {
                spec.first_value = Some("0".to_string());
            }
        }

        if spec.optional_value.is_none() {
            if !spec.values.is_empty() {
                spec.optional_value = spec.values.first().cloned();
            } else if spec.calver_format.is_none() {
                spec.optional_value = spec.first_value.clone();
            }
        }

        Self {
            value: value.map(ToString::to_string),
            spec,
        }
    }

    /// Return the effective current value of this component.
    ///
    /// Falls back to the `spec.first_value` if no explicit value is set.
    #[must_use]
    pub fn value(&self) -> Option<&str> {
        self.value
            .as_deref()
            .or(self.spec.optional_value.as_deref())
            .or(self.spec.first_value.as_deref())
    }

    /// Return a new `Component` initialized with its `spec.first_value`.
    ///
    /// Useful for resetting dependent components.
    #[must_use]
    pub fn first(&self) -> Self {
        Self {
            value: self.spec.first_value.clone(),
            ..self.clone()
        }
    }

    /// Bump this component according to its specification.
    ///
    /// A component with a list of values gets the next one, a `CalVer` component the date that its
    /// [`VersionSpec`] was made on, and any other the next number.
    ///
    /// # Errors
    /// Returns `BumpError::Numeric` or `BumpError::Values` if there is no next value.
    pub fn bump(&self) -> Result<Self, BumpError> {
        if self.spec.is_calver() {
            return Ok(self.first());
        }
        let value = if self.spec.values.is_empty() {
            // numeric
            let func = numeric::NumericFunction::new(
                self.spec.first_value.as_deref(),
                self.spec.optional_value.as_deref(),
            )?;
            let value = self
                .value
                .as_deref()
                .unwrap_or(self.spec.first_value.as_deref().unwrap_or("0"));
            func.bump(value)?
        } else {
            let func = values::ValuesFunction::new(self.spec.values.as_slice());

            let Some(first_value) = self.spec.values.first() else {
                return Err(BumpError::Values(values::Error::MaxReached {
                    allowed: self.spec.values.clone(),
                }));
            };

            let value = self
                .value
                .as_deref()
                .or(self.spec.optional_value.as_deref())
                .unwrap_or(first_value.as_str());
            func.bump(value).map(ToString::to_string)?
        };
        Ok(Self {
            value: Some(value),
            ..self.clone()
        })
    }
}

// impl config::VersionComponentSpec {
//     /// Generate a version component from the configuration
//     pub fn build_component(&self, value: Option<&str>) -> VersionComponent {
//         VersionComponent::new(value, self.clone())
//     }
// }

/// A `calver_format` with a placeholder that is no part of a date.
#[derive(thiserror::Error, Debug)]
#[error("invalid `calver_format` of component {component:?}")]
pub struct InvalidCalverFormat {
    component: String,
    source: FormatError,
}

/// The placeholders of a `calver_format`, which [calver.org](https://calver.org) names, except for
/// the ISO weeks `VV` and years `GGGG`.
fn calver_placeholders(date: NaiveDate) -> HashMap<&'static str, String> {
    // calver.org counts a short year from 2000, so 2106 is 106.
    let year = date.year();
    let short_year = if year >= 2000 {
        year - 2000
    } else {
        year % 100
    };
    let format = |format: &str| date.format(format).to_string();
    HashMap::from([
        ("YYYY", format("%Y")),
        ("YY", short_year.to_string()),
        ("0Y", format!("{short_year:02}")),
        ("MMM", format("%b")),
        ("MM", format("%-m")),
        ("0M", format("%m")),
        ("DD", format("%-d")),
        ("0D", format("%d")),
        ("JJJ", format("%-j")),
        ("00J", format("%j")),
        ("Q", date.quarter().to_string()),
        ("WW", format("%-W")),
        ("0W", format("%W")),
        ("UU", format("%-U")),
        ("0U", format("%U")),
        ("VV", format("%-V")),
        ("0V", format("%V")),
        ("GGGG", format("%G")),
        ("GG", format("%-g")),
        ("0G", format("%g")),
    ])
}

/// Represents a parsed version, storing its components and bumping rules.
///
/// Holds component values and the `VersionSpec` that governs dependencies and resets.
#[derive(Debug, Clone)]
pub struct Version {
    components: IndexMap<String, Component>,
    spec: VersionSpec,
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_map()
            .entries(self.components.iter().map(|(k, v)| (k, v.value())))
            .finish()
    }
}

impl IntoIterator for Version {
    type Item = (String, Component);
    type IntoIter = indexmap::map::IntoIter<String, Component>;
    fn into_iter(self) -> Self::IntoIter {
        self.components.into_iter()
    }
}

impl<'a> IntoIterator for &'a Version {
    type Item = (&'a String, &'a Component);
    type IntoIter = indexmap::map::Iter<'a, String, Component>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

/// A version that the `parse` pattern does not match.
#[derive(thiserror::Error, Debug)]
#[error("version {version:?} does not match `parse`: {pattern}")]
pub struct InvalidVersion {
    version: String,
    pattern: String,
}

impl Version {
    /// Parse a version string into a Version object.
    ///
    /// # Errors
    ///
    /// Returns [`InvalidVersion`] if `regex` finds no component in `value`.
    pub fn parse(
        value: &str,
        regex: &regex::Regex,
        version_spec: &VersionSpec,
    ) -> Result<Self, InvalidVersion> {
        let parsed = parse_raw_version(value, regex);
        if parsed.is_empty() {
            return Err(InvalidVersion {
                version: value.to_string(),
                pattern: regex.to_string(),
            });
        }
        Ok(version_spec.build(&parsed))
    }

    /// Serialize the version using one of the given serialization patterns.
    ///
    /// Patterns that tried in order, except for incompatible patterns, which are attempted at last.
    ///
    /// # Errors
    /// If the version cannot be serialized using the first pattern.
    pub fn serialize<'a, K, V, S>(
        &self,
        serialize_version_patterns: impl IntoIterator<Item = &'a PythonFormatString>,
        ctx: &HashMap<K, V, S>,
    ) -> Result<String, SerializeError>
    where
        K: std::borrow::Borrow<str> + std::hash::Hash + Eq + std::fmt::Debug,
        V: AsRef<str> + std::fmt::Debug,
        S: std::hash::BuildHasher,
    {
        serialize_version(self, serialize_version_patterns, ctx)
    }

    /// Retrieve a component by its name.
    ///
    /// # Examples
    /// ```no_run
    /// let v: bumpversion::version::Version = todo!();
    /// if let Some(comp) = v.get("minor") {
    ///     println!("minor = {}", comp.value().unwrap());
    /// }
    /// ```
    pub fn get<Q>(&self, component: &Q) -> Option<&Component>
    where
        Q: ?Sized + std::hash::Hash + indexmap::Equivalent<String>,
    {
        self.components.get(component)
    }

    /// Iterate over the version components in order.
    #[must_use]
    pub fn iter(&self) -> indexmap::map::Iter<'_, String, Component> {
        self.components.iter()
    }

    /// Iterate over names of non-optional components (those with explicit values).
    pub fn required_component_names(&self) -> impl Iterator<Item = &str> {
        self.iter()
            .filter(|(_, v)| v.value() != v.spec.optional_value.as_deref())
            .map(|(k, _)| k.as_str())
    }

    /// The version components that depend on the given component and are always incremented.
    fn always_incr_dependencies(&self) -> HashMap<&str, HashSet<&str>> {
        self.spec
            .components_to_always_increment
            .iter()
            .map(|comp_name| (comp_name.as_str(), self.spec.dependents(comp_name)))
            .collect()
    }

    /// The version components that always increment.
    fn increment_always_incr(&self) -> Result<HashMap<&str, Component>, BumpError> {
        let components = self
            .spec
            .components_to_always_increment
            .iter()
            .map(|comp_name| {
                let component = self
                    .components
                    .get(comp_name)
                    .ok_or_else(|| BumpError::InvalidComponent(comp_name.clone()))?;
                component
                    .bump()
                    .map(|bumped_comp| (comp_name.as_str(), bumped_comp))
            })
            .collect::<Result<_, _>>()?;
        Ok(components)
    }

    /// Return the components that always increment and their dependents
    fn always_increment(&self) -> Result<(HashMap<&str, Component>, HashSet<&str>), BumpError> {
        let values = self.increment_always_incr()?;
        let mut dependents = self.always_incr_dependencies();
        for (comp_name, value) in &values {
            if self
                .components
                .get(*comp_name)
                .is_some_and(|current_value| value.value() == current_value.value())
            {
                dependents.remove(comp_name);
            }
        }
        let unique_dependents: HashSet<&str> = dependents.values().flatten().copied().collect();
        Ok((values, unique_dependents))
    }

    /// Increase the value of the specified component.
    ///
    /// This will reset its dependents, and return a new `Version`.
    ///
    /// # Errors
    ///
    /// Returns [`BumpError`] if the component does not exist or its value cannot be incremented.
    pub fn bump(&self, component: &str) -> Result<Self, BumpError> {
        if !self.components.contains_key(component) {
            return Err(BumpError::InvalidComponent(component.to_string()));
        }

        let mut new_components = self.components.clone();
        let (always_increment_values, mut components_to_reset) = self.always_increment()?;

        new_components.extend(
            always_increment_values
                .into_iter()
                .map(|(k, v)| (k.to_string(), v)),
        );

        let should_reset = components_to_reset.contains(component);
        if !should_reset {
            let bumped = self
                .components
                .get(component)
                .ok_or_else(|| BumpError::InvalidComponent(component.to_string()))?
                .bump()?;
            new_components.insert(component.to_string(), bumped);
            let dependants = self.spec.dependents(component);
            components_to_reset.extend(dependants);
        }

        for comp_name in components_to_reset {
            let component = self
                .components
                .get(comp_name)
                .ok_or_else(|| BumpError::InvalidComponent(comp_name.to_string()))?;
            // A component that always increments keeps counting instead.
            if component.spec.independent != Some(true) && !component.spec.always_increment {
                new_components.insert(comp_name.to_string(), component.first());
            }
        }

        Ok(Self {
            components: new_components,
            ..self.clone()
        })
    }
}

/// Specification of version components, dependencies, and auto-increment rules.
///
/// Defines the order of components, which depend on which, and which always increment.
#[derive(Debug, Clone, Default)]
#[expect(
    clippy::module_name_repetitions,
    reason = "the public name distinguishes a complete specification from component specifications"
)]
pub struct VersionSpec {
    components: VersionComponentConfigs,
    dependency_map: HashMap<String, Vec<String>>,
    components_to_always_increment: Vec<String>,
}

impl VersionSpec {
    /// Create a `VersionSpec` from component configurations.
    ///
    /// Builds the dependency map, identifies always-increment components and gives the `CalVer`
    /// components the current date.
    ///
    /// # Errors
    ///
    /// Returns [`InvalidCalverFormat`] if a `calver_format` has an unknown placeholder.
    pub fn from_components(
        components: VersionComponentConfigs,
    ) -> Result<Self, InvalidCalverFormat> {
        Self::from_components_on(components, chrono::Local::now().date_naive())
    }

    /// Creates a `VersionSpec` as [`from_components`](Self::from_components) does on `today`.
    fn from_components_on(
        mut components: VersionComponentConfigs,
        today: NaiveDate,
    ) -> Result<Self, InvalidCalverFormat> {
        for (name, spec) in &mut components {
            if let Some(format) = spec.calver_format.as_ref().filter(|_| spec.is_calver()) {
                let date = format.format(&calver_placeholders(today), true);
                let date = date.map_err(|source| InvalidCalverFormat {
                    component: name.clone(),
                    source,
                })?;
                spec.first_value = Some(date);
                spec.optional_value = None;
            }
        }

        let mut dependency_map: HashMap<String, Vec<String>> = HashMap::new();
        let components_to_always_increment: Vec<String> = components
            .iter()
            .filter_map(|(comp_name, comp_config)| {
                if comp_config.always_increment {
                    Some(comp_name)
                } else {
                    None
                }
            })
            .cloned()
            .collect();

        // An independent component is left out of the chain, so the one after it depends on the one
        // before it.
        let mut chain = components.iter();
        let mut previous_component = chain.next().map(|(comp_name, _)| comp_name);
        for (comp_name, comp_config) in chain {
            if comp_config.independent == Some(true) {
                continue;
            }
            if let Some(depends_on) = comp_config.depends_on.as_ref().or(previous_component) {
                dependency_map
                    .entry(depends_on.clone())
                    .or_default()
                    .push(comp_name.clone());
            }
            previous_component = Some(comp_name);
        }

        Ok(Self {
            components,
            dependency_map,
            components_to_always_increment,
        })
    }

    /// Return the set of component names that transitively depend on `comp_name`.
    #[must_use]
    pub fn dependents(&self, comp_name: &str) -> HashSet<&str> {
        use std::collections::VecDeque;
        let mut stack: VecDeque<&String> = self
            .dependency_map
            .get(comp_name)
            .map(|deps| deps.iter())
            .unwrap_or_default()
            .collect();
        let mut visited: HashSet<&str> = HashSet::new();

        while let Some(e) = stack.pop_front() {
            if !visited.contains(e.as_str()) {
                visited.insert(e);
                for dep in self
                    .dependency_map
                    .get(e)
                    .map(|deps| deps.iter())
                    .unwrap_or_default()
                {
                    stack.push_front(dep);
                }
            }
        }
        visited
    }

    /// Build a `Version` instance from raw parsed values.
    ///
    /// # Arguments
    /// * `raw_components` - Mapping from component names to parsed string values.
    #[must_use]
    pub fn build(&self, raw_components: &RawVersion) -> Version {
        let components = self
            .components
            .iter()
            .map(|(comp_name, comp_config)| {
                let comp_value = raw_components.get(comp_name.as_str()).copied();
                let component = Component::new(comp_value, comp_config.clone());
                (comp_name.clone(), component)
            })
            .collect();
        Version {
            components,
            spec: self.clone(),
        }
    }
}

/// Errors that can occur when serializing a `Version`.
#[derive(thiserror::Error, Debug)]
pub enum SerializeError {
    /// No provided pattern could serialize the given version.
    #[error("version {version} has no valid formats")]
    NoValidFormat {
        /// The version that failed to serialize.
        version: Box<Version>,
        /// List of attempted (index, format pattern) pairs.
        formats: Vec<(usize, PythonFormatString)>,
    },
    /// A template could not be rendered.
    #[error(transparent)]
    Format(#[from] crate::f_string::FormatError),
}

/// Attempts to serialize a version with the given serialization format.
///
/// - valid serialization patterns are those that are renderable with the given context
/// - formats that contain all required components are preferred
/// - the shortest valid serialization pattern is used
/// - if two patterns are equally short, the first one is used
/// - if no valid serialization pattern is found, an error is raised
fn serialize_version<'a, K, V, S>(
    version: &Version,
    serialize_patterns: impl IntoIterator<Item = &'a PythonFormatString>,
    ctx: &HashMap<K, V, S>,
) -> Result<String, SerializeError>
where
    K: std::borrow::Borrow<str> + std::hash::Hash + Eq + std::fmt::Debug,
    V: AsRef<str> + std::fmt::Debug,
    S: std::hash::BuildHasher,
{
    tracing::debug!(?version, "serializing");

    let ctx: HashMap<&str, &str> = ctx
        .iter()
        .map(|(k, v)| (k.borrow(), v.as_ref()))
        .chain(version.iter().map(|(k, v)| (k.as_str(), v.as_ref())))
        .collect();

    let required_component_names: HashSet<_> = version.required_component_names().collect();

    // TODO(roman): could also avoid allocation of indices when using stable sort?
    let mut patterns: Vec<(usize, &'a PythonFormatString)> =
        serialize_patterns.into_iter().enumerate().collect();

    patterns.sort_by_key(|(idx, pattern)| {
        let labels: HashSet<&str> = pattern.named_arguments().collect();
        let has_required_components = required_component_names.is_subset(&labels);
        let num_labels = labels.len();
        (std::cmp::Reverse(has_required_components), num_labels, *idx)
    });

    let (_, chosen_pattern) =
        patterns
            .first()
            .copied()
            .ok_or_else(|| SerializeError::NoValidFormat {
                version: Box::new(version.clone()),
                formats: patterns
                    .into_iter()
                    .map(|(idx, format_string)| (idx, format_string.clone()))
                    .collect(),
            })?;

    tracing::debug!(format = ?chosen_pattern, "serialization format");
    let serialized = chosen_pattern.format(&ctx, true)?;
    tracing::debug!(serialized, "serialized");

    Ok(serialized)
}

/// Parse a version string into a dictionary of the parts and values using a regular expression.
///
/// # Errors
/// If the `parse_pattern` is not a valid regular expression.
fn parse_raw_version<'a>(version: &'a str, pattern: &'a regex::Regex) -> RawVersion<'a> {
    if version.is_empty() {
        tracing::warn!("version string is empty");
        return RawVersion::default();
    }

    tracing::debug!(version, ?pattern, "parsing version");

    let Some(matches) = pattern.captures(version) else {
        tracing::debug!(?pattern, ?version, "pattern does not parse current version",);
        return RawVersion::default();
    };

    let parsed: RawVersion = pattern
        .capture_names()
        .flatten()
        .filter_map(|name| matches.name(name).map(|value| (name, value.as_str())))
        .collect();

    tracing::debug!(?parsed, "parsed version");

    parsed
}

#[cfg(test)]
mod tests {
    use crate::{
        config,
        diagnostics::BufferedPrinter,
        f_string::PythonFormatString,
        version::{Version, VersionSpec},
    };
    use chrono::NaiveDate;
    use color_eyre::eyre::{self, OptionExt as _};
    use similar_asserts::assert_eq as sim_assert_eq;
    use std::collections::HashMap;

    #[test]
    fn test_parse_raw_version() -> eyre::Result<()> {
        crate::tests::init();

        let parse_regex = regex::Regex::new(r"(?P<major>\d+)\.(?P<minor>\d+)\.(?P<patch>\d+)")?;
        sim_assert_eq!(
            super::parse_raw_version("2.1.3", &parse_regex),
            [("major", "2"), ("minor", "1"), ("patch", "3")]
                .into_iter()
                .collect::<super::RawVersion>(),
        );
        Ok(())
    }

    #[test]
    fn test_minor_bump_keeps_patch_component() -> eyre::Result<()> {
        crate::tests::init();

        let toml = indoc::indoc! {r#"
            [tool.bumpversion]
            current_version = "0.0.4"
            tag = true
            tag_name = "{new_version}"
            allow_dirty = false
            commit = true
            pre_commit_hooks = []
            post_commit_hooks = []
        "#};

        let printer = BufferedPrinter::default();
        let file_id = printer.add_source_file("pyproject.toml".to_string(), toml.to_string());
        let strict = true;
        let mut diagnostics = vec![];

        let config = config::Config::from_pyproject_toml(toml, file_id, strict, &mut diagnostics)?
            .ok_or_else(|| eyre::eyre!("expected config to be present"))?
            .finalize();

        let components = config::version::version_component_configs(&config);
        let version_spec = VersionSpec::from_components(components)?;

        let current_version =
            Version::parse("0.0.4", &config.global.parse_version_pattern, &version_spec)?;

        let new_version = current_version.bump("minor")?;
        let ctx = HashMap::<String, String>::new();
        let new_version_serialized =
            new_version.serialize(&config.global.serialize_version_patterns, &ctx)?;

        sim_assert_eq!(new_version_serialized, "0.1.0");
        Ok(())
    }

    /// The version that a bump of `component` on 24 December 2026 makes of `current`, with
    /// `calver_format` and `settings` for the component `date`, from a TOML and an INI config.
    fn calver_bumps(
        [parse, serialize, calver_format, settings]: [&str; 4],
        current: &str,
        component: &str,
    ) -> eyre::Result<[String; 2]> {
        let toml = indoc::formatdoc! {r#"
            [tool.bumpversion]
            parse = '{parse}'
            serialize = ["{serialize}"]

            [tool.bumpversion.parts.date]
            calver_format = "{calver_format}"
            {settings}
        "#, serialize = serialize.replace(", ", r#"", ""#)};
        let ini = indoc::formatdoc! {"
            [bumpversion]
            parse = {parse}
            serialize = {serialize}

            [bumpversion:part:date]
            calver_format = {calver_format}
            {settings}
        "};
        let today = NaiveDate::from_ymd_opt(2026, 12, 24).ok_or_eyre("invalid date")?;
        let bump = |config: Option<config::Config>| -> eyre::Result<String> {
            let config = config
                .ok_or_eyre("expected config to be present")?
                .finalize();
            let components = config::version::version_component_configs(&config);
            let spec = VersionSpec::from_components_on(components, today)?;
            let version = Version::parse(current, &config.global.parse_version_pattern, &spec)?;
            let ctx = HashMap::<String, String>::new();
            let patterns = &config.global.serialize_version_patterns;
            Ok(version.bump(component)?.serialize(patterns, &ctx)?)
        };
        Ok([
            bump(config::Config::from_pyproject_toml(
                &toml,
                0,
                true,
                &mut vec![],
            )?)?,
            bump(config::Config::from_ini(&ini, 0, &mut vec![])?)?,
        ])
    }

    /// A `CalVer` component gets the date of every bump, and a new date resets the components
    /// behind it. These are the results of bump-my-version.
    #[test]
    fn test_calver_bump() -> eyre::Result<()> {
        crate::tests::init();

        let ymd = "{YYYY}.{MM}.{DD}";
        let every_bump = [
            r"(?P<date>\d+\.\d+\.\d+)\.(?P<patch>\d+)",
            "{date}.{patch}",
            ymd,
            "",
        ];
        let mut own_bump = every_bump;
        own_bump[3] = "always_increment = false";
        let mut empty = every_bump;
        empty[2] = "";
        let suffix = [
            r"(?P<major>\d+)(\+(?P<date>\d+))?",
            "{major}+{date}, {major}",
            "{YYYY}{0M}{0D}",
            "",
        ];
        let mut independent = suffix;
        independent[3] = indoc::indoc! {"
            always_increment = false
            independent = true"};
        let prefix = [
            r"((?P<date>\d+)-)?(?P<major>\d+)",
            "{date}-{major}",
            "{YYYY}{0M}{0D}",
            "",
        ];
        let mut optional = suffix;
        optional[3] = "optional_value = 20261224";
        for (config, current, component, new) in [
            (every_bump, "2026.11.3.4", "date", "2026.12.24.0"),
            (every_bump, "2026.11.3.4", "patch", "2026.12.24.0"),
            (every_bump, "2026.12.24.0", "patch", "2026.12.24.1"),
            (own_bump, "2026.11.3.4", "date", "2026.12.24.0"),
            (own_bump, "2026.11.3.4", "patch", "2026.11.3.5"),
            (empty, "2026.11.3.4", "patch", "2026.11.3.5"),
            (suffix, "1+20261101", "major", "2+20261224"),
            // A date that no bump sets is the current one if the version has none.
            (independent, "1+20261101", "major", "2+20261101"),
            (independent, "1", "major", "2+20261224"),
            (prefix, "1", "major", "20261224-2"),
            // A date is always part of the version.
            (optional, "1+20261101", "major", "2+20261224"),
        ] {
            let bumped = calver_bumps(config, current, component)?;
            sim_assert_eq!(bumped, [new, new], "{component} of {current}");
        }

        // A mistake stops every bump, also one that does not need the date.
        let mut mistake = own_bump;
        mistake[2] = "{YYYY}.{mm}";
        let error = calver_bumps(mistake, "2026.11.3.4", "patch");
        let error = error.err().ok_or_eyre("the mistake went unnoticed")?;
        sim_assert_eq!(
            format!("{error:#}"),
            r#"invalid `calver_format` of component "date": missing argument "mm""#
        );
        Ok(())
    }

    /// Every placeholder, on a day of the first week of its year and on one where the ISO year is
    /// another one. The values are those of Python's `strftime`.
    #[test]
    fn test_calver_placeholders() -> eyre::Result<()> {
        let format = "{YYYY} {YY} {0Y} {MMM} {MM} {0M} {DD} {0D} {JJJ} {00J} {Q} {WW} {0W} {UU} \
                      {0U} {VV} {0V} {GGGG} {GG} {0G}";
        let format = PythonFormatString::parse(format)?;
        for (year, month, day, expected) in [
            (
                2009,
                1,
                2,
                "2009 9 09 Jan 1 01 2 02 2 002 1 0 00 0 00 1 01 2009 9 09",
            ),
            (
                2027,
                1,
                3,
                "2027 27 27 Jan 1 01 3 03 3 003 1 0 00 1 01 53 53 2026 26 26",
            ),
            (
                2106,
                10,
                9,
                "2106 106 106 Oct 10 10 9 09 282 282 4 40 40 40 40 40 40 2106 6 06",
            ),
        ] {
            let date = NaiveDate::from_ymd_opt(year, month, day).ok_or_eyre("invalid date")?;
            let formatted = format.format(&super::calver_placeholders(date), true)?;
            sim_assert_eq!(formatted, expected);
        }
        Ok(())
    }

    #[test]
    fn test_values_bump() -> eyre::Result<()> {
        crate::tests::init();

        let values = vec![
            "alpha".to_string(),
            "beta".to_string(),
            "rc".to_string(),
            "final".to_string(),
        ];
        let func = super::values::ValuesFunction::new(&values);

        sim_assert_eq!(func.bump("alpha")?, "beta");
        sim_assert_eq!(func.bump("beta")?, "rc");
        sim_assert_eq!(func.bump("rc")?, "final");
        assert!(func.bump("final").is_err());
        assert!(func.bump("invalid").is_err());

        Ok(())
    }
}
