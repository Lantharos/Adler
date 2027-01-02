use thermal_apps::updates::{
    AppUpdateConfig, AppUpdateSource, AppUpdatesSection, UpdatePolicy, stable_channel,
};

/// Where whatever keeps an AppImage of the app current finds its next version. Adler apps don't
/// update themselves: Schelf does it for the apps it installed, and AppImage managers go by this.
#[derive(Clone, Debug, PartialEq)]
pub enum Updates {
    /// The latest release of a GitHub repository.
    Github { owner: String, repository: String },
    /// A `.zsync` file that is always the newest.
    Zsync { url: String },
}

impl Updates {
    /// Reads `[updates]`. There is nothing to put in an AppImage for apps that only Schelf updates.
    pub fn resolve(section: Option<AppUpdatesSection>) -> Result<Option<Self>, String> {
        let Some(config) = section
            .map(AppUpdatesSection::resolve)
            .transpose()?
            .flatten()
        else {
            return Ok(None);
        };
        check(&config)?;
        Ok(match config.source {
            AppUpdateSource::Schelf => None,
            AppUpdateSource::Http { url } => Some(Self::Zsync { url }),
            AppUpdateSource::Github { repository } => {
                let (owner, repository) = repository
                    .split_once('/')
                    .expect("the repository is checked already");
                Some(Self::Github {
                    owner: owner.to_owned(),
                    repository: repository.to_owned(),
                })
            }
        })
    }

    /// The update information AppImages carry, for an app whose files start with `executable`.
    pub fn information(&self, executable: &str, machine: &str) -> String {
        match self {
            Self::Github { owner, repository } => format!(
                "gh-releases-zsync|{owner}|{repository}|latest|{executable}-*-{machine}.AppImage.zsync"
            ),
            Self::Zsync { url } => format!("zsync|{url}"),
        }
    }
}

fn check(config: &AppUpdateConfig) -> Result<(), String> {
    let unused = [
        ("channel", config.channel != stable_channel()),
        ("policy", config.policy != UpdatePolicy::Automatic),
        ("install_mode", config.install_mode != Default::default()),
        ("public_key", !config.public_key.is_empty()),
        ("package_kind", config.package_kind.is_some()),
    ];
    if let Some((key, _)) = unused.iter().find(|(_, set)| *set) {
        return Err(format!(
            "App.toml: updates.{key} does nothing, since Adler apps are updated by what installed them"
        ));
    }
    if let AppUpdateSource::Http { url } = &config.source
        && !url.ends_with(".zsync")
    {
        return Err("App.toml: updates.url has to be a .zsync file, which `adler bundle` makes next to the AppImage".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;

    use super::*;

    fn resolve(text: &str) -> Result<Option<Updates>, String> {
        #[derive(Deserialize)]
        struct File {
            updates: AppUpdatesSection,
        }
        Updates::resolve(Some(toml::from_str::<File>(text).unwrap().updates))
    }

    #[test]
    fn an_appimage_says_where_its_next_version_is() {
        let github = resolve("[updates]\nprovider = \"github\"\nrepository = \"alice/notes\"")
            .unwrap()
            .unwrap();
        assert_eq!(
            github.information("notes", "x86_64"),
            "gh-releases-zsync|alice|notes|latest|notes-*-x86_64.AppImage.zsync"
        );
        assert_eq!(resolve("[updates]\nprovider = \"schelf\""), Ok(None));
    }

    #[test]
    fn what_an_adler_app_cant_do_is_an_error() {
        for text in [
            "[updates]\nprovider = \"schelf\"\nchannel = \"beta\"",
            "[updates]\nprovider = \"schelf\"\npolicy = \"manual\"",
            "[updates]\nprovider = \"http\"\nurl = \"https://example.com/feed.json\"",
        ] {
            assert!(resolve(text).is_err(), "{text}");
        }
    }
}
