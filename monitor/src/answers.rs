use serde::Serialize;
#[derive(Debug, Clone, Serialize)]
pub struct Paragraph {
    pub text: String,
    pub cites: Vec<String>,
}
