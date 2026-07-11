use std::sync::Arc;
use tracing::debug;

use crate::connector::traits::ConnectorError;
use crate::core::registry::Registry;
use crate::core::skill::{Skill, ToolKind};

/// High-level manager that orchestrates cross-tool skill operations.
#[derive(Clone)]
pub struct SkillManager {
    registry: Arc<Registry>,
}

impl SkillManager {
    pub fn new(registry: Arc<Registry>) -> Self {
        Self { registry }
    }

    /// Discover all skills across all tools.
    pub async fn discover_all(&self) -> Result<Vec<Skill>, ConnectorError> {
        self.registry.discover_all().await
    }

    /// Get all discovered skills.
    pub async fn get_all_skills(&self) -> Vec<Skill> {
        self.registry.get_all_skills().await
    }

    /// Get all available tool kinds.
    pub fn get_tools(&self) -> Vec<ToolKind> {
        self.registry.get_tools()
    }

    /// Install a skill from one tool to another.
    pub async fn install_to(
        &self,
        skill: &Skill,
        target: &ToolKind,
    ) -> Result<(), ConnectorError> {
        let connector = self
            .registry
            .get_connector(target)
            .ok_or_else(|| ConnectorError::Other(format!("No connector for tool '{}'", target)))?;

        connector.install(skill).await?;
        debug!("Installed '{}' from {} to {}", skill.name, skill.source_tool, target);
        Ok(())
    }

    /// Uninstall a skill from a specific tool.
    pub async fn uninstall_from(
        &self,
        name: &str,
        tool: &ToolKind,
    ) -> Result<(), ConnectorError> {
        let connector = self
            .registry
            .get_connector(tool)
            .ok_or_else(|| ConnectorError::Other(format!("No connector for tool '{}'", tool)))?;

        connector.uninstall(name).await?;
        Ok(())
    }

    /// Toggle enabled/disabled for a skill.
    pub async fn toggle_enabled(
        &self,
        name: &str,
        tool: &ToolKind,
        enabled: bool,
    ) -> Result<(), ConnectorError> {
        let connector = self
            .registry
            .get_connector(tool)
            .ok_or_else(|| ConnectorError::Other(format!("No connector for tool '{}'", tool)))?;

        connector.set_enabled(name, enabled).await?;
        Ok(())
    }

    /// Check if a skill name is installed on a specific tool.
    pub fn is_installed(&self, name: &str, tool: &ToolKind) -> bool {
        self.registry
            .get_connector(tool)
            .map(|c| c.is_installed(name))
            .unwrap_or(false)
    }
}
