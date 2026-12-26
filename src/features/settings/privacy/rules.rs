use gettextrs::gettext;
use tdlib_rs::enums::UserPrivacySettingRule as Rule;
use tdlib_rs::types::{UserPrivacySettingRuleAllowUsers, UserPrivacySettingRuleRestrictUsers};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Audience {
    Everybody,
    Contacts,
    Nobody,
}

impl Audience {
    pub const ALL: [Audience; 3] = [Audience::Everybody, Audience::Contacts, Audience::Nobody];

    pub fn label(self) -> String {
        match self {
            Audience::Everybody => gettext("Everybody"),
            Audience::Contacts => gettext("My Contacts"),
            Audience::Nobody => gettext("Nobody"),
        }
    }

    /// "Always allow" says nothing new when everybody is allowed.
    pub fn has_allowed(self) -> bool {
        self != Audience::Everybody
    }

    pub fn has_denied(self) -> bool {
        self != Audience::Nobody
    }
}

/// One setting's rules, split into the audience and its exceptions.
#[derive(Clone, Debug, PartialEq)]
pub struct Rules {
    pub audience: Audience,
    pub allowed: Vec<i64>,
    pub denied: Vec<i64>,
    /// Exceptions made in other apps, such as groups or Premium users: kept as they are.
    others: Vec<Rule>,
}

impl Rules {
    /// TDLib applies the first rule that matches and denies the rest, so no audience is Nobody.
    pub fn parse(rules: Vec<Rule>) -> Self {
        let mut parsed = Self {
            audience: Audience::Nobody,
            allowed: Vec::new(),
            denied: Vec::new(),
            others: Vec::new(),
        };
        for rule in rules {
            match rule {
                Rule::AllowAll => {
                    parsed.audience = Audience::Everybody;
                    break;
                }
                Rule::RestrictAll => break,
                Rule::AllowContacts => parsed.audience = Audience::Contacts,
                Rule::AllowUsers(users) => parsed.allowed.extend(users.user_ids),
                Rule::RestrictUsers(users) => parsed.denied.extend(users.user_ids),
                other => parsed.others.push(other),
            }
        }
        parsed
    }

    pub fn build(&self) -> Vec<Rule> {
        let mut rules = Vec::new();
        if self.audience.has_allowed() && !self.allowed.is_empty() {
            rules.push(Rule::AllowUsers(UserPrivacySettingRuleAllowUsers {
                user_ids: self.allowed.clone(),
            }));
        }
        if self.audience.has_denied() && !self.denied.is_empty() {
            rules.push(Rule::RestrictUsers(UserPrivacySettingRuleRestrictUsers {
                user_ids: self.denied.clone(),
            }));
        }
        rules.extend(
            self.others
                .iter()
                .filter(|rule| self.applies(rule))
                .cloned(),
        );
        rules.push(match self.audience {
            Audience::Everybody => Rule::AllowAll,
            Audience::Contacts => Rule::AllowContacts,
            Audience::Nobody => Rule::RestrictAll,
        });
        rules
    }

    fn applies(&self, rule: &Rule) -> bool {
        match rule {
            Rule::AllowBots | Rule::AllowPremiumUsers | Rule::AllowChatMembers(_) => {
                self.audience.has_allowed()
            }
            _ => self.audience.has_denied(),
        }
    }

    /// The audience and the number of exceptions: "My Contacts (+2, −1)".
    pub fn summary(&self) -> String {
        let (mut allowed, mut denied) = (self.allowed.len(), self.denied.len());
        for rule in &self.others {
            match rule {
                Rule::AllowChatMembers(chats) => allowed += chats.chat_ids.len(),
                Rule::RestrictChatMembers(chats) => denied += chats.chat_ids.len(),
                Rule::AllowBots | Rule::AllowPremiumUsers => allowed += 1,
                _ => denied += 1,
            }
        }

        let mut counts = Vec::new();
        if self.audience.has_allowed() && allowed > 0 {
            counts.push(format!("+{allowed}"));
        }
        if self.audience.has_denied() && denied > 0 {
            counts.push(format!("−{denied}"));
        }
        if counts.is_empty() {
            self.audience.label()
        } else {
            format!("{} ({})", self.audience.label(), counts.join(", "))
        }
    }
}

#[cfg(test)]
mod tests {
    use tdlib_rs::types::UserPrivacySettingRuleAllowChatMembers;

    use super::*;

    fn allow(ids: &[i64]) -> Rule {
        Rule::AllowUsers(UserPrivacySettingRuleAllowUsers {
            user_ids: ids.to_vec(),
        })
    }

    fn restrict(ids: &[i64]) -> Rule {
        Rule::RestrictUsers(UserPrivacySettingRuleRestrictUsers {
            user_ids: ids.to_vec(),
        })
    }

    #[test]
    fn rules_survive_a_round_trip() {
        let groups =
            Rule::AllowChatMembers(UserPrivacySettingRuleAllowChatMembers { chat_ids: vec![-5] });
        for rules in [
            vec![Rule::AllowAll],
            vec![Rule::RestrictAll],
            vec![restrict(&[1]), Rule::AllowAll],
            vec![allow(&[1, 2]), restrict(&[3]), groups, Rule::AllowContacts],
        ] {
            assert_eq!(Rules::parse(rules.clone()).build(), rules);
        }
    }

    #[test]
    fn missing_audience_is_nobody() {
        assert_eq!(Rules::parse(Vec::new()).audience, Audience::Nobody);
        assert_eq!(Rules::parse(vec![allow(&[1])]).audience, Audience::Nobody);
        assert_eq!(
            Rules::parse(vec![Rule::AllowContacts, Rule::RestrictAll]).audience,
            Audience::Contacts
        );
    }

    #[test]
    fn pointless_exceptions_are_not_sent() {
        let mut rules = Rules::parse(vec![allow(&[1]), restrict(&[2]), Rule::AllowContacts]);
        rules.audience = Audience::Everybody;
        assert_eq!(rules.build(), vec![restrict(&[2]), Rule::AllowAll]);
        rules.audience = Audience::Nobody;
        assert_eq!(rules.build(), vec![allow(&[1]), Rule::RestrictAll]);
    }
}
