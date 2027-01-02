use serde::Deserialize;

include!(concat!(env!("OUT_DIR"), "/licences.rs"));

const LIST: &str = include_str!("../../../../credits/credits.json");
const THIS_APP: &str = "windows";

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Credit {
    pub name: String,
    pub by: String,
    pub purpose: String,
    pub link: String,
    pub licence: String,
    text: String,
    apps: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Group {
    pub name: String,
    pub credits: Vec<Credit>,
}

impl Credit {
    pub fn terms(&self) -> &'static str {
        LICENCES
            .iter()
            .find(|(name, _)| *name == self.text)
            .map_or("", |(_, terms)| terms)
    }

    pub fn open(&self) -> Result<(), String> {
        open::that_detached(&self.link).map_err(|error| format!("Could not open the link: {error}"))
    }
}

pub fn credits() -> Vec<Group> {
    let mut groups: Vec<Group> = serde_json::from_str(LIST).expect("the credits cannot be read");
    for group in &mut groups {
        group
            .credits
            .retain(|credit| credit.apps.iter().any(|app| app == THIS_APP));
    }
    groups.retain(|group| !group.credits.is_empty());
    groups
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_credit_has_its_licence_and_a_link() {
        let groups = credits();
        assert!(!groups.is_empty());
        for credit in groups.iter().flat_map(|group| &group.credits) {
            assert!(!credit.terms().trim().is_empty(), "{}", credit.name);
            assert!(credit.link.starts_with("https://"), "{}", credit.name);
        }
    }

    #[test]
    fn only_what_this_app_uses_is_credited() {
        let groups = credits();
        let named = |name: &str| {
            groups
                .iter()
                .flat_map(|group| &group.credits)
                .any(|credit| credit.name == name)
        };
        assert!(named("Snow"));
        assert!(named("windows-rs"));
        assert!(!named("OkHttp"));
    }

    #[test]
    fn a_licence_names_its_own_author() {
        let groups = credits();
        let snow = groups
            .iter()
            .flat_map(|group| &group.credits)
            .find(|credit| credit.name == "Snow")
            .unwrap();
        assert!(snow.terms().contains("Jake McGinty"));
    }
}
