use std::path::{Path, PathBuf};

use evidence_client::{Client, Extension, ExtensionCallError, RegistrationError, core};

struct Root;

impl Extension for Root {
    type Request = PathBuf;
    type Response = PathBuf;
    type Error = core::Error;

    fn call(&self, directory: &Path, path: PathBuf) -> core::Result<PathBuf> {
        core::Project::open(&directory.join(path)).map(|project| project.root().to_owned())
    }
}

struct Other;

impl Extension for Other {
    type Request = ();
    type Response = ();
    type Error = std::convert::Infallible;

    fn call(&self, _directory: &Path, (): ()) -> Result<(), Self::Error> {
        Ok(())
    }
}

#[test]
fn dispatches_a_typed_extension_in_the_clients_directory() -> Result<(), Box<dyn std::error::Error>>
{
    let temp = tempfile::tempdir()?;
    let mut client = Client::new(temp.path());
    let root = client.initialize(Some(Path::new("project")), false)?;
    let nested = root.join("nested");
    std::fs::create_dir(&nested)?;
    let mut nested_client = Client::new(nested);
    client.register_extension("root", Root)?;

    assert!(matches!(
        nested_client.call_extension::<Root>("root", PathBuf::new()),
        Err(ExtensionCallError::NotRegistered(_))
    ));
    nested_client.register_extension("root", Root)?;
    assert!(matches!(
        nested_client.register_extension("root", Other),
        Err(RegistrationError::Duplicate(_))
    ));
    assert!(matches!(
        nested_client.register_extension("../root", Root),
        Err(RegistrationError::InvalidName(_))
    ));
    assert!(matches!(
        nested_client.call_extension::<Other>("root", ()),
        Err(ExtensionCallError::WrongType(_))
    ));
    assert!(matches!(
        nested_client.call_extension::<Root>("root", "missing".into()),
        Err(ExtensionCallError::Failed(core::Error::Io { .. }))
    ));
    assert_eq!(
        client.call_extension::<Root>("root", "project".into())?,
        root
    );
    assert_eq!(
        nested_client.call_extension::<Root>("root", PathBuf::new())?,
        root
    );
    assert_eq!(nested_client.project()?.root(), root);
    Ok(())
}
