//! Claude Code's installed skill roots are read-only discovery sources.
//! Plugin manifests, hooks, commands, agents and MCP settings are NOT run or
//! imported as executable capabilities. The owner must explicitly copy and
//! enable each SKILL.md using the existing skill lifecycle.
use std::path::{Path,PathBuf};

const LABEL:&str="Claude Code";
pub(super) fn is_claude_source(source:&str)->bool{source.starts_with(LABEL)}

pub(super) fn roots(workspace:&Path,home:&Path)->Vec<(String,PathBuf)>{
    [
      ("Claude Code · 작업공간 스킬",workspace.join(".claude").join("skills")),
      ("Claude Code · 개인 스킬",home.join(".claude").join("skills")),
      ("Claude Code · 작업공간 명령",workspace.join(".claude").join("commands")),
      ("Claude Code · 개인 명령",home.join(".claude").join("commands")),
      ("Claude Code · 설치된 플러그인",home.join(".claude").join("plugins").join("cache")),
      ("Claude Code · 마켓플레이스",home.join(".claude").join("plugins").join("marketplaces")),
    ].into_iter().map(|(source,dir)|(source.to_owned(),dir)).collect()
}

#[cfg(test)]
mod tests{
 use super::*;
 #[test]
 fn includes_current_claude_skill_and_plugin_roots_without_executing_them(){
    let paths=roots(Path::new("/work"),Path::new("/home/example"));
    assert_eq!(paths.len(),6);
    assert!(paths.iter().any(|(_,p)|p==Path::new("/work/.claude/skills")));
    assert!(paths.iter().any(|(_,p)|p==Path::new("/home/example/.claude/plugins/cache")));
    assert!(paths.iter().any(|(_,p)|p==Path::new("/work/.claude/commands")));
    assert!(paths.iter().any(|(_,p)|p==Path::new("/home/example/.claude/commands")));
    assert!(paths.iter().all(|(source,_)|is_claude_source(source)));
 }
}
