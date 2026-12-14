use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
pub struct ProjectConfig {
    pub project: ProjectMeta,
    #[serde(default)]
    pub contexts: BTreeMap<String, ContextSpec>,
    #[serde(default)]
    pub taxonomy: ProjectTaxonomy,
    #[serde(default)]
    pub purity: PurityConfig,
    #[serde(default)]
    pub invariants: InvariantsConfig,
    #[serde(default)]
    pub web: WebConfig,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ProjectMeta {
    pub name: String,
    pub display_name: String,
    pub description: String,
    pub kb_root: PathBuf,
    pub profile: PathBuf,
    #[serde(default)]
    pub contracts_root: Option<PathBuf>,
    #[serde(default)]
    pub services_root: Option<PathBuf>,
    #[serde(default)]
    pub web_root: Option<PathBuf>,
    #[serde(default)]
    pub tui_root: Option<PathBuf>,
    #[serde(default)]
    pub tests_root: Option<PathBuf>,
    pub kit_root: PathBuf,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ContextSpec {
    pub code: String,
    pub display_name: String,
    #[serde(default)]
    pub has_http: bool,
    #[serde(default)]
    pub publishes_events: bool,
    #[serde(default)]
    pub schema: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ProjectTaxonomy {
    #[serde(default = "default_shared_owner")]
    pub shared_owner: String,
    #[serde(default = "default_general_code")]
    pub general_code: String,
    #[serde(default)]
    pub topic_tags: Vec<String>,
}

fn default_shared_owner() -> String {
    "shared".to_owned()
}

fn default_general_code() -> String {
    "GEN".to_owned()
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct PurityConfig {
    #[serde(default)]
    pub forbidden_terms: Vec<String>,
    #[serde(default)]
    pub forbidden_id_prefixes: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct InvariantsConfig {
    #[serde(default)]
    pub dockerfile: Option<PathBuf>,
    #[serde(default)]
    pub compose_file: Option<PathBuf>,
    #[serde(default)]
    pub env_doc_file: Option<PathBuf>,
    #[serde(default = "default_prod_stage_name")]
    pub prod_stage_name: String,
    #[serde(default)]
    pub dev_only_features: Vec<String>,
    #[serde(default)]
    pub dev_only_binaries: Vec<String>,
    #[serde(default)]
    pub one_shot_services: Vec<String>,
    #[serde(default = "default_true")]
    pub require_localhost_ports: bool,
    #[serde(default = "default_true")]
    pub require_restart_policy: bool,
}

impl Default for InvariantsConfig {
    fn default() -> Self {
        Self {
            dockerfile: None,
            compose_file: None,
            env_doc_file: None,
            prod_stage_name: default_prod_stage_name(),
            dev_only_features: Vec::new(),
            dev_only_binaries: Vec::new(),
            one_shot_services: Vec::new(),
            require_localhost_ports: true,
            require_restart_policy: true,
        }
    }
}

fn default_prod_stage_name() -> String {
    "build-prod".to_owned()
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Deserialize)]
pub struct WebConfig {
    #[serde(default = "default_testing_package")]
    pub testing_package: String,
    #[serde(default = "default_design_systems_package")]
    pub design_systems_package: String,
}

impl Default for WebConfig {
    fn default() -> Self {
        Self {
            testing_package: default_testing_package(),
            design_systems_package: default_design_systems_package(),
        }
    }
}

fn default_testing_package() -> String {
    "@kit/testing".to_owned()
}

fn default_design_systems_package() -> String {
    "@kit/design-systems".to_owned()
}

#[derive(Debug, Clone, Deserialize)]
pub struct ProfileConfig {
    pub profile: ProfileMeta,
    pub frontmatter: FrontmatterRules,
    pub taxonomy: ProfileTaxonomy,
    #[serde(default)]
    pub directories: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub required_extensions: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub required_sections: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub non_knowledge_files: NonKnowledgeFiles,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ProfileMeta {
    pub name: String,
    pub okf_version: String,
    pub extension_prefix: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct FrontmatterRules {
    pub canonical_keys: Vec<String>,
    pub required_keys: Vec<String>,
    pub statuses: Vec<String>,
    pub human_actor_prefix: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ProfileTaxonomy {
    pub concept_kinds: Vec<String>,
    pub rule_kinds: Vec<String>,
    pub rule_scopes: Vec<String>,
    pub operation_kinds: Vec<String>,
    pub triggers: Vec<String>,
    pub validation_modes: Vec<String>,
    pub computation_kinds: Vec<String>,
    pub kind_tags: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NonKnowledgeFiles {
    #[serde(default = "default_root_plain")]
    pub root_plain: Vec<String>,
    #[serde(default = "default_index_name")]
    pub index_name: String,
}

impl Default for NonKnowledgeFiles {
    fn default() -> Self {
        Self {
            root_plain: default_root_plain(),
            index_name: default_index_name(),
        }
    }
}

fn default_root_plain() -> Vec<String> {
    vec![
        "README.md".to_owned(),
        "CONVENTIONS.md".to_owned(),
        "log.md".to_owned(),
    ]
}

fn default_index_name() -> String {
    "index.md".to_owned()
}

pub struct WorkspacePaths {
    pub root: PathBuf,
    pub project: ProjectConfig,
    pub profile: ProfileConfig,
}

impl WorkspacePaths {
    pub fn load(start_dir: &Path) -> Result<Self> {
        let root = find_repo_root(start_dir)?;
        let project_path = root.join("project.toml");
        let project_src = fs::read_to_string(&project_path)
            .with_context(|| format!("failed to read {}", project_path.display()))?;
        let project: ProjectConfig = toml::from_str(&project_src)
            .with_context(|| format!("invalid TOML in {}", project_path.display()))?;

        let profile_path = root.join(&project.project.profile);
        let profile_src = fs::read_to_string(&profile_path)
            .with_context(|| format!("failed to read {}", profile_path.display()))?;
        let profile: ProfileConfig = toml::from_str(&profile_src)
            .with_context(|| format!("invalid TOML in {}", profile_path.display()))?;

        Ok(Self {
            root,
            project,
            profile,
        })
    }

    pub fn kb_dir(&self) -> PathBuf {
        self.root.join(&self.project.project.kb_root)
    }

    pub fn kit_dir(&self) -> PathBuf {
        self.root.join(&self.project.project.kit_root)
    }

    pub fn contracts_dir(&self) -> Option<PathBuf> {
        self.project
            .project
            .contracts_root
            .as_ref()
            .map(|p| self.root.join(p))
    }

    pub fn services_dir(&self) -> Option<PathBuf> {
        self.project
            .project
            .services_root
            .as_ref()
            .map(|p| self.root.join(p))
    }

    pub fn web_dir(&self) -> Option<PathBuf> {
        self.project
            .project
            .web_root
            .as_ref()
            .map(|p| self.root.join(p))
    }

    pub fn tui_dir(&self) -> Option<PathBuf> {
        self.project
            .project
            .tui_root
            .as_ref()
            .map(|p| self.root.join(p))
    }

    pub fn tests_dir(&self) -> Option<PathBuf> {
        self.project
            .project
            .tests_root
            .as_ref()
            .map(|p| self.root.join(p))
    }

    pub fn context_codes(&self) -> BTreeSet<String> {
        self.project
            .contexts
            .values()
            .map(|c| c.code.clone())
            .collect()
    }

    pub fn context_names(&self) -> BTreeSet<String> {
        self.project.contexts.keys().cloned().collect()
    }
}

pub fn find_repo_root(start: &Path) -> Result<PathBuf> {
    let mut current = if start.is_absolute() {
        start.to_path_buf()
    } else {
        std::env::current_dir()?.join(start)
    };
    loop {
        if current.join("project.toml").is_file() {
            return Ok(current);
        }
        if !current.pop() {
            bail!(
                "could not locate project.toml in {} or any parent directory",
                start.display()
            );
        }
    }
}
