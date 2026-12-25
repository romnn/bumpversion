//! Integration tests for version component bumping.

use bumpversion::{
    config::version::VersionComponentSpec,
    version::{Component, VersionSpec},
};
use color_eyre::eyre::{self, OptionExt as _};

#[test]
fn test_numeric_bump() -> eyre::Result<()> {
    let spec = VersionComponentSpec::default();
    let component = Component::new(Some("1"), spec);
    let bumped = component.bump()?;
    assert_eq!(bumped.value(), Some("2"));
    Ok(())
}

#[test]
fn test_numeric_bump_first_value() -> eyre::Result<()> {
    let spec = VersionComponentSpec {
        first_value: Some("1".to_string()),
        ..Default::default()
    };
    let component = Component::new(None, spec.clone());
    // Initial value should be first_value ("1")
    assert_eq!(component.value(), Some("1"));

    // Bump should go to 2
    let bumped = component.bump()?;
    assert_eq!(bumped.value(), Some("2"));
    Ok(())
}

#[test]
fn test_values_bump() -> eyre::Result<()> {
    let spec = VersionComponentSpec {
        values: vec!["alpha".to_string(), "beta".to_string(), "gamma".to_string()],
        ..Default::default()
    };

    let component = Component::new(Some("alpha"), spec.clone());
    let bumped = component.bump()?;
    assert_eq!(bumped.value(), Some("beta"));

    let bumped = bumped.bump()?;
    assert_eq!(bumped.value(), Some("gamma"));

    assert!(bumped.bump().is_err(), "Should error on max value");
    Ok(())
}

#[test]
fn test_values_optional_value() -> eyre::Result<()> {
    let spec = VersionComponentSpec {
        values: vec!["alpha".to_string(), "beta".to_string(), "gamma".to_string()],
        optional_value: Some("gamma".to_string()),
        ..Default::default()
    };

    let component = Component::new(None, spec.clone());

    // With optional_value set to "gamma", a missing value defaults to "gamma".
    assert_eq!(component.value(), Some("gamma"));

    // Bumping "gamma" (last value) should fail
    assert!(component.bump().is_err());

    // If we explicitly set it to "alpha", it should bump to "beta"
    let component_alpha = Component::new(Some("alpha"), spec.clone());
    assert_eq!(component_alpha.value(), Some("alpha"));
    let bumped = component_alpha.bump()?;
    assert_eq!(bumped.value(), Some("beta"));
    Ok(())
}

#[test]
fn test_reset_to_first() {
    let spec = VersionComponentSpec::default(); // numeric, first_value defaults to "0"
    let component = Component::new(Some("5"), spec);
    let reset = component.first();
    assert_eq!(reset.value(), Some("0"));
}

#[test]
fn test_reset_to_first_values() {
    let spec = VersionComponentSpec {
        values: vec!["a".to_string(), "b".to_string()],
        ..Default::default()
    };
    let component = Component::new(Some("b"), spec);
    let reset = component.first();
    assert_eq!(reset.value(), Some("a"));
}

/// Bump `component` of a version `1.2.7.3` whose third component has the settings `build`.
fn bump_with_build(build: &VersionComponentSpec, component: &str) -> eyre::Result<String> {
    let names = ["major", "minor", "build", "patch"];
    let components = names
        .iter()
        .map(|name| {
            let spec = match *name {
                "build" => build.clone(),
                _ => VersionComponentSpec::default(),
            };
            (name.to_string(), spec)
        })
        .collect();
    let version = VersionSpec::from_components(components)?
        .build(&names.into_iter().zip(["1", "2", "7", "3"]).collect());
    let bumped = version.bump(component)?;
    let values = names.map(|name| bumped.get(name).and_then(Component::value));
    let values: Option<Vec<&str>> = values.into_iter().collect();
    Ok(values.ok_or_eyre("a component has no value")?.join("."))
}

/// An independent component keeps its value, and the components behind it are reset without it.
#[test]
fn test_reset_passes_over_an_independent_component() -> eyre::Result<()> {
    let build = VersionComponentSpec {
        independent: Some(true),
        ..VersionComponentSpec::default()
    };
    assert_eq!(bump_with_build(&build, "minor")?, "1.3.7.0");
    assert_eq!(bump_with_build(&build, "build")?, "1.2.8.3");
    assert_eq!(bump_with_build(&build, "patch")?, "1.2.7.4");
    Ok(())
}

/// A component that always increments does so in the bumps that would reset it as well.
#[test]
fn test_always_increment_is_not_reset() -> eyre::Result<()> {
    let build = VersionComponentSpec {
        always_increment: true,
        ..VersionComponentSpec::default()
    };
    assert_eq!(bump_with_build(&build, "minor")?, "1.3.8.0");
    assert_eq!(bump_with_build(&build, "build")?, "1.2.8.0");
    Ok(())
}
