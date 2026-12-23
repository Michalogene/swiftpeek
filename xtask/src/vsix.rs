//! `cargo xtask vsix [--out dir]`: the VS Code extension of `editors/vscode/` as an installable
//! `swiftpeek-vscode-<version>.vsix` (ADR-0028).
//!
//! A VSIX is a zip with two descriptors next to the `extension/` folder. The extension is plain
//! JavaScript without dependencies, so no npm install, bundler or `vsce` is needed: the
//! archive is written with the reproducible zip writer of `dist.rs`. Publishing it
//! (`vsce publish --packagePath`, `ovsx publish`) is a manual step (docs/release.md).

use std::fmt::Write as _;
use std::path::Path;

use swiftpeek_protocol::Json;

use crate::dist::{VERSION, write_zip};

/// What `icon` names in the manifest (`cargo xtask icon` draws it).
const ICON: &str = "icon.png";

/// The files of the extension: (path in `extension/`, source in the repository).
const PAYLOAD: &[(&str, &str)] = &[
    ("package.json", "editors/vscode/package.json"),
    ("README.md", "editors/vscode/README.md"),
    (ICON, "editors/vscode/icon.png"),
    ("LICENSE.txt", "LICENSE-MIT"),
    ("LICENSE-APACHE.txt", "LICENSE-APACHE"),
    ("extension.js", "editors/vscode/extension.js"),
    ("lib/cli.js", "editors/vscode/lib/cli.js"),
    ("lib/diagnostics.js", "editors/vscode/lib/diagnostics.js"),
    ("lib/mcp.js", "editors/vscode/lib/mcp.js"),
];

const CONTENT_TYPES: &str = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
<Default Extension=\".json\" ContentType=\"application/json\"/>\
<Default Extension=\".js\" ContentType=\"application/javascript\"/>\
<Default Extension=\".md\" ContentType=\"text/markdown\"/>\
<Default Extension=\".png\" ContentType=\"image/png\"/>\
<Default Extension=\".txt\" ContentType=\"text/plain\"/>\
<Default Extension=\".vsixmanifest\" ContentType=\"text/xml\"/>\
</Types>\n";

/// Writes the package; returns its path and size.
pub(crate) fn run(root: &Path, out: &Path) -> Result<String, String> {
    let (name, bytes) = package(root)?;
    std::fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
    let path = out.join(name);
    std::fs::write(&path, &bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(format!("{}  {} bytes", path.display(), bytes.len()))
}

fn package(root: &Path) -> Result<(String, Vec<u8>), String> {
    let mut files = Vec::new();
    let mut manifest = Json::Null;
    for (name, source) in PAYLOAD {
        if *name == ICON {
            let bytes = std::fs::read(root.join(source)).map_err(|e| format!("{source}: {e}"))?;
            files.push((format!("extension/{name}"), bytes));
            continue;
        }
        // LF whatever the checkout: the same package on every machine.
        let text = std::fs::read_to_string(root.join(source))
            .map_err(|e| format!("{source}: {e}"))?
            .replace("\r\n", "\n");
        if *name == "package.json" {
            manifest = text.parse().map_err(|e| format!("{source}: {e}"))?;
        }
        files.push((format!("extension/{name}"), text.into_bytes()));
    }
    let version = field(&manifest, "/version")?;
    if version != VERSION {
        return Err(format!(
            "editors/vscode/package.json is version {version}, the workspace is {VERSION}"
        ));
    }
    let mut all = vec![
        (
            "extension.vsixmanifest".to_owned(),
            vsix_manifest(&manifest)?.into_bytes(),
        ),
        (
            "[Content_Types].xml".to_owned(),
            CONTENT_TYPES.as_bytes().to_vec(),
        ),
    ];
    all.append(&mut files);
    Ok((format!("swiftpeek-vscode-{version}.vsix"), write_zip(&all)))
}

fn field<'a>(manifest: &'a Json, pointer: &str) -> Result<&'a str, String> {
    manifest
        .pointer(pointer)
        .and_then(Json::as_str)
        .ok_or_else(|| format!("editors/vscode/package.json: no string at {pointer}"))
}

fn joined(manifest: &Json, key: &str) -> String {
    manifest
        .get(key)
        .and_then(Json::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Json::as_str)
                .collect::<Vec<_>>()
                .join(",")
        })
        .unwrap_or_default()
}

fn xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// `extension.vsixmanifest`, as the Marketplace and `code --install-extension` read it.
fn vsix_manifest(m: &Json) -> Result<String, String> {
    let repository = field(m, "/repository/url")?.trim_end_matches(".git");
    let mut properties = String::new();
    for (id, value) in [
        (
            "Microsoft.VisualStudio.Code.Engine",
            field(m, "/engines/vscode")?,
        ),
        ("Microsoft.VisualStudio.Code.ExtensionDependencies", ""),
        ("Microsoft.VisualStudio.Code.ExtensionPack", ""),
        ("Microsoft.VisualStudio.Code.ExtensionKind", "workspace"),
        ("Microsoft.VisualStudio.Code.LocalizedLanguages", ""),
        ("Microsoft.VisualStudio.Code.ExecutesCode", "true"),
        ("Microsoft.VisualStudio.Services.Links.Source", repository),
        ("Microsoft.VisualStudio.Services.Links.GitHub", repository),
        (
            "Microsoft.VisualStudio.Services.Links.Support",
            field(m, "/bugs/url")?,
        ),
        (
            "Microsoft.VisualStudio.Services.GitHubFlavoredMarkdown",
            "true",
        ),
    ] {
        let _ = write!(
            properties,
            "<Property Id=\"{id}\" Value=\"{}\"/>",
            xml(value)
        );
    }
    Ok(format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
         <PackageManifest Version=\"2.0.0\" \
         xmlns=\"http://schemas.microsoft.com/developer/vsx-schema/2011\">\n\
         <Metadata>\n\
         <Identity Language=\"en-US\" Id=\"{}\" Version=\"{}\" Publisher=\"{}\"/>\n\
         <DisplayName>{}</DisplayName>\n\
         <Description xml:space=\"preserve\">{}</Description>\n\
         <Tags>{}</Tags>\n\
         <Categories>{}</Categories>\n\
         <GalleryFlags>Public</GalleryFlags>\n\
         <Properties>{properties}</Properties>\n\
         <License>extension/LICENSE.txt</License>\n\
         <Icon>extension/{icon}</Icon>\n\
         </Metadata>\n\
         <Installation><InstallationTarget Id=\"Microsoft.VisualStudio.Code\"/></Installation>\n\
         <Dependencies/>\n\
         <Assets>\n\
         <Asset Type=\"Microsoft.VisualStudio.Code.Manifest\" Path=\"extension/package.json\" \
         Addressable=\"true\"/>\n\
         <Asset Type=\"Microsoft.VisualStudio.Services.Content.Details\" \
         Path=\"extension/README.md\" Addressable=\"true\"/>\n\
         <Asset Type=\"Microsoft.VisualStudio.Services.Content.License\" \
         Path=\"extension/LICENSE.txt\" Addressable=\"true\"/>\n\
         <Asset Type=\"Microsoft.VisualStudio.Services.Icons.Default\" \
         Path=\"extension/{icon}\" Addressable=\"true\"/>\n\
         </Assets>\n\
         </PackageManifest>\n",
        xml(field(m, "/name")?),
        xml(field(m, "/version")?),
        xml(field(m, "/publisher")?),
        xml(field(m, "/displayName")?),
        xml(field(m, "/description")?),
        xml(&joined(m, "keywords")),
        xml(&joined(m, "categories")),
        icon = xml(field(m, "/icon")?),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn json_file(path: &str) -> Json {
        std::fs::read_to_string(crate::workspace_root().join(path))
            .unwrap()
            .parse()
            .unwrap()
    }

    #[test]
    fn the_package_is_reproducible_and_complete() {
        let root = crate::workspace_root();
        let (name, bytes) = package(&root).unwrap();
        assert_eq!(name, format!("swiftpeek-vscode-{VERSION}.vsix"));
        assert_eq!(package(&root).unwrap().1, bytes);
        // Every module the extension requires is in the package, and nothing else is needed.
        let packed: BTreeSet<&str> = PAYLOAD.iter().map(|(n, _)| *n).collect();
        for (file, source) in PAYLOAD.iter().filter(|(n, _)| n.ends_with(".js")) {
            let text = std::fs::read_to_string(root.join(source)).unwrap();
            for part in text.split("require(\"").skip(1) {
                let module = part.split('"').next().unwrap();
                if module == "vscode" || module.starts_with("node:") {
                    continue;
                }
                let module = module.trim_start_matches("./");
                let path = match file.rsplit_once('/') {
                    Some((dir, _)) => format!("{dir}/{module}"),
                    None => module.to_owned(),
                };
                assert!(packed.contains(path.as_str()), "{file} requires {path}");
            }
        }
        let m = json_file("editors/vscode/package.json");
        assert!(m.get("dependencies").is_none(), "no runtime dependency");
        assert_eq!(m["icon"], ICON);
    }

    /// Everything that ships with SwiftPeek carries the workspace version.
    #[test]
    fn versions_follow_the_workspace() {
        for path in [
            "editors/vscode/package.json",
            "plugins/swiftpeek/.claude-plugin/plugin.json",
        ] {
            assert_eq!(json_file(path)["version"], VERSION, "{path}");
        }
    }

    /// The places `docs/contributing/devices.md` asks to declare a device in.
    #[test]
    fn every_device_is_declared_everywhere() {
        let root = crate::workspace_root();
        let ids: Vec<&str> = swiftpeek_conformance::DEVICES.iter().map(|d| d.0).collect();
        let profiles: Vec<&str> = swiftpeek_devices::ALL.iter().map(|d| d.id).collect();
        assert_eq!(ids, profiles, "DEVICES of crates/conformance");
        for path in [
            "crates/protocol/src/tools.rs",
            "crates/swiftpeek/src/main.rs",
            "docs/devices.md",
        ] {
            let text = std::fs::read_to_string(root.join(path)).unwrap();
            for id in &ids {
                assert!(text.contains(id), "{path} does not list {id}");
            }
        }
    }

    /// The marketplace lists the plugin of this repository, and the plugin starts the same
    /// server as `swiftpeek setup`.
    #[test]
    fn the_agent_plugin_is_consistent() {
        let root = crate::workspace_root();
        let market = json_file(".claude-plugin/marketplace.json");
        let entry = &market["plugins"][0];
        let source = entry["source"].as_str().unwrap().trim_start_matches("./");
        let plugin = json_file(&format!("{source}/.claude-plugin/plugin.json"));
        assert_eq!(entry["name"], plugin["name"]);
        let icon = plugin["icon"].as_str().unwrap().trim_start_matches("./");
        assert!(root.join(source).join(icon).is_file(), "{icon}");
        let mcp = json_file(&format!("{source}/.mcp.json"));
        assert_eq!(
            mcp["mcpServers"]["swiftpeek"],
            swiftpeek_protocol::json!({ "command": "swiftpeek", "args": ["mcp"] })
        );
        // The skill: front matter with the folder's name and a description agents can match.
        let skill = std::fs::read_to_string(root.join(source).join("skills/swiftpeek/SKILL.md"))
            .unwrap()
            .replace("\r\n", "\n");
        let front = skill
            .strip_prefix("---\n")
            .and_then(|s| s.split_once("\n---\n"))
            .unwrap()
            .0;
        assert!(front.lines().any(|l| l == "name: swiftpeek"));
        let description = front
            .lines()
            .find_map(|l| l.strip_prefix("description: "))
            .unwrap();
        assert!((80..=1024).contains(&description.chars().count()));
    }
}
