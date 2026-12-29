//! Put the skill where AI agents look for it.
use crate::Res;
use std::{env, fs, path::Path};

const SKILL: &str = include_str!("../skills/phone-drop/SKILL.md");

/// Folders in which an agent keeps its own files. Named here because there is no way to ask for them.
/// OpenCode also reads the skills of Claude Code.
const AGENTS: [&str; 2] = [".claude", ".codex"];
/// The folder that many other agents share.
const SHARED: &str = ".agents";

pub fn setup() -> Res<()> {
    for line in add(Path::new(&env::var("HOME")?))? {
        println!("{line}");
    }
    println!("Start a new agent session, then say: I want to upload a file");
    println!("If this computer has a firewall, allow TCP ports 28780 to 28787.");
    Ok(())
}

fn add(home: &Path) -> Res<Vec<String>> {
    let mut agents: Vec<&str> = AGENTS.into_iter().filter(|a| home.join(a).is_dir()).collect();
    if agents.is_empty() || home.join(SHARED).is_dir() {
        agents.push(SHARED);
    }
    let mut lines = Vec::new();
    for agent in agents {
        let folder = home.join(agent).join("skills/phone-drop");
        // Someone who linked it, for example to a checkout, wants to keep it that way.
        if folder.is_symlink() {
            lines.push(format!("The skill is already linked: {}", folder.display()));
            continue;
        }
        fs::create_dir_all(&folder)?;
        fs::write(folder.join("SKILL.md"), SKILL)?;
        lines.push(format!("Added the skill: {}", folder.display()));
    }
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_the_skill_for_the_agents_that_exist() {
        let home = env::temp_dir().join(format!("phone-drop-setup-{}", std::process::id()));
        let skill = |agent: &str| home.join(agent).join("skills/phone-drop/SKILL.md");
        fs::create_dir_all(&home).unwrap();
        add(&home).unwrap();
        assert!(skill(".agents").exists() && !skill(".claude").exists());

        fs::create_dir_all(home.join(".claude")).unwrap();
        fs::create_dir_all(home.join(".codex/skills")).unwrap();
        std::os::unix::fs::symlink(&home, home.join(".codex/skills/phone-drop")).unwrap();
        assert_eq!(add(&home).unwrap().len(), 3);
        assert_eq!(fs::read_to_string(skill(".claude")).unwrap(), SKILL);
        assert!(!home.join("SKILL.md").exists(), "wrote through a link");
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn skill_has_what_agents_need_to_find_it() {
        assert!(SKILL.starts_with("---\nname: phone-drop\ndescription: "));
    }
}
