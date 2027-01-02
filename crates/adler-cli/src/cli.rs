use std::path::PathBuf;

use clap::{
    Parser, Subcommand,
    builder::styling::{AnsiColor, Effects, Style, Styles},
};

use crate::bundle::Target;

const STYLES: Styles = Styles::styled()
    .header(AnsiColor::Blue.on_default().effects(Effects::BOLD))
    .usage(AnsiColor::Blue.on_default().effects(Effects::BOLD))
    .literal(Style::new().bold())
    .error(AnsiColor::Red.on_default().effects(Effects::BOLD));

/// Make native desktop apps with Rust behind an interface in TSX
#[derive(Parser)]
#[command(name = "adler", version, styles = STYLES)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand)]
pub enum Command {
    /// Start an app in a new folder
    New {
        /// The folder, which also names the app
        folder: PathBuf,
        /// What the system knows the app as, such as org.example.Notes
        #[arg(long)]
        id: Option<String>,
        /// Draw every control yourself instead of using Kontur's
        #[arg(long)]
        plain: bool,
        /// Leave getting the interface's packages for later
        #[arg(long)]
        no_install: bool,
    },
    /// Run the app and show changes as you save them
    Dev {
        /// The app's folder
        #[arg(default_value = ".")]
        project: PathBuf,
        /// What the app is opened with
        #[arg(last = true)]
        args: Vec<String>,
    },
    /// Look for mistakes in types, bindings, messages, the icon and App.toml
    Check {
        /// The app's folder
        #[arg(default_value = ".")]
        project: PathBuf,
    },
    /// Write the TypeScript module the interface calls the Rust side through
    Bindings {
        /// The app's folder
        #[arg(default_value = ".")]
        project: PathBuf,
        /// Fail if the module is out of date instead of writing it
        #[arg(long)]
        check: bool,
    },
    /// Build the program as people get it
    Build {
        /// The app's folder
        #[arg(default_value = ".")]
        project: PathBuf,
    },
    /// Pack the app for people to install
    Bundle {
        /// The app's folder
        #[arg(default_value = ".")]
        project: PathBuf,
        /// What to make, separated by commas
        #[arg(
            long = "target",
            value_enum,
            default_value = "appimage",
            value_delimiter = ','
        )]
        targets: Vec<Target>,
        /// Where the packages go instead of target/release/bundle
        #[arg(long)]
        out: Option<PathBuf>,
        /// Also write what was made as JSON to standard output
        #[arg(long)]
        json: bool,
    },
    /// Put the app in the menu, run from its folder by `adler dev`
    Install {
        /// The app's folder
        #[arg(default_value = ".")]
        project: PathBuf,
    },
    /// Take the app out of the menu again
    Uninstall {
        /// The app's folder, or its id when the folder is gone
        #[arg(default_value = ".")]
        app: String,
    },
    /// Write the icon in every size the system shows it in
    Icon {
        /// A square picture, instead of the one in App.toml
        image: Option<PathBuf>,
        /// Where the icons go
        #[arg(long, default_value = "icons")]
        out: PathBuf,
        /// The app's folder
        #[arg(long, default_value = ".")]
        project: PathBuf,
    },
    /// Show the app and what this computer builds it with
    Info {
        /// The app's folder
        #[arg(default_value = ".")]
        project: PathBuf,
    },
}
