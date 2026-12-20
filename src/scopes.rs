#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    Render,
    Read,
    Review,
    Edit,
    Git,
}

impl Scope {
    pub const ALL: [Scope; 5] = [Scope::Render, Scope::Read, Scope::Review, Scope::Edit, Scope::Git];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Render => "render",
            Self::Read => "read",
            Self::Review => "review",
            Self::Edit => "edit",
            Self::Git => "git",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|scope| scope.as_str() == name)
    }
}

pub fn allows_any(allowed: &[Scope], accepted: &[Scope]) -> bool {
    accepted.iter().any(|scope| allowed.contains(scope))
}
