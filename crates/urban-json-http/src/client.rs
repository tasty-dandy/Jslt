//! Client HTTP commun aux plugins qui parlent au réseau.

use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use encoding_rs::Encoding;
use percent_encoding::percent_decode_str;
use urban_json::support::str_repr;
use urban_json::{Error, Result};
use ureq::Agent;
use ureq::tls::TlsConfig;
use url::Url;

const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);

/// Taille au-delà de laquelle une réponse est refusée plutôt que d'épuiser la
/// mémoire.
const MAX_BODY: u64 = 200_000_000;

/// Requête HTTP à envoyer.
#[derive(Debug, Clone)]
pub struct Request {
    /// Méthode, `GET` par défaut.
    pub method: String,
    /// Adresse, `http` ou `https`.
    pub url: String,
    /// Paramètres ajoutés à l'adresse.
    pub query: Vec<(String, String)>,
    /// En-têtes ; un nom répété garde sa dernière valeur.
    pub headers: Vec<(String, String)>,
    /// Corps.
    pub body: Option<Vec<u8>>,
    /// Délai total, 30 secondes par défaut ; `None` pour ne pas en fixer.
    pub timeout: Option<Duration>,
    /// Nombre de redirections suivies, aucune par défaut.
    pub redirects: u32,
    /// Vérifie le certificat du serveur.
    pub verify_certs: bool,
}

/// Réponse reçue, quel que soit son statut.
#[derive(Debug, Clone)]
pub struct Response {
    /// Statut HTTP.
    pub status: u16,
    /// En-têtes, noms en minuscules, valeurs répétées jointes par une virgule.
    pub headers: Vec<(String, String)>,
    /// Corps.
    pub body: Vec<u8>,
}

impl Request {
    /// `GET` d'une adresse, avec les réglages par défaut.
    pub fn new(url: &str) -> Request {
        Request {
            method: "GET".into(),
            url: url.into(),
            query: Vec::new(),
            headers: Vec::new(),
            body: None,
            timeout: Some(DEFAULT_TIMEOUT),
            redirects: 0,
            verify_certs: true,
        }
    }

    /// Envoie la requête. `function` nomme la fonction appelante dans les erreurs.
    pub fn send(&self, function: &str) -> Result<Response> {
        let invalid =
            |why: String| Error::new(format!("{function} : requête invalide vers {} ({why})", str_repr(&self.url)));
        let mut url = Url::parse(&self.url).map_err(|error| invalid(error.to_string()))?;
        if !matches!(url.scheme(), "http" | "https") {
            return Err(invalid(format!("protocole non pris en charge '{}'", url.scheme())));
        }
        if !self.query.is_empty() {
            url.query_pairs_mut().extend_pairs(&self.query);
        }
        let mut request = http::Request::builder().method(self.method.as_str());
        if let Some(headers) = request.headers_mut() {
            if let Some(credentials) = credentials(&mut url) {
                headers.insert("authorization", credentials.parse().map_err(|_| invalid("identifiants".into()))?);
            }
            for (name, value) in &self.headers {
                let header = http::HeaderName::try_from(name.as_str());
                let value = http::HeaderValue::from_str(value);
                let (Ok(header), Ok(value)) = (header, value) else {
                    return Err(invalid(format!("en-tête '{name}'")));
                };
                headers.insert(header, value);
            }
        }
        let request = request.uri(url.as_str());
        let failed = |error: ureq::Error| {
            Error::new(format!("{function} : appel impossible vers {} ({error})", str_repr(&self.url)))
        };
        let response = match &self.body {
            Some(body) => self.agent().run(request.body(body.as_slice()).map_err(|error| invalid(error.to_string()))?),
            None => self.agent().run(request.body(()).map_err(|error| invalid(error.to_string()))?),
        };
        let mut response = response.map_err(failed)?;
        let mut headers: Vec<(String, String)> = Vec::new();
        for (name, value) in response.headers() {
            let value = String::from_utf8_lossy(value.as_bytes());
            match headers.iter_mut().find(|(known, _)| known == name.as_str()) {
                Some((_, values)) => *values = format!("{values}, {value}"),
                None => headers.push((name.to_string(), value.into_owned())),
            }
        }
        let status = response.status().as_u16();
        let body = response.body_mut().with_config().limit(MAX_BODY).read_to_vec().map_err(failed)?;
        Ok(Response { status, headers, body })
    }

    fn agent(&self) -> Agent {
        let config = Agent::config_builder()
            .timeout_global(self.timeout)
            .max_redirects(self.redirects)
            .http_status_as_error(false)
            .user_agent(concat!("urban-json/", env!("CARGO_PKG_VERSION")))
            .tls_config(TlsConfig::builder().disable_verification(!self.verify_certs).build());
        Agent::new_with_config(config.build())
    }
}

/// Retire de l'adresse les identifiants `utilisateur:mot de passe@` et en fait
/// un en-tête d'authentification.
fn credentials(url: &mut Url) -> Option<String> {
    if url.username().is_empty() && url.password().is_none() {
        return None;
    }
    let plain = |text: &str| percent_decode_str(text).decode_utf8_lossy().into_owned();
    let pair = format!("{}:{}", plain(url.username()), plain(url.password().unwrap_or_default()));
    let _ = url.set_username("");
    let _ = url.set_password(None);
    Some(format!("Basic {}", STANDARD.encode(pair)))
}

impl Response {
    /// Valeur d'un en-tête, nom en minuscules.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(known, _)| known == name).map(|(_, value)| value.as_str())
    }

    /// Texte du corps, selon l'encodage annoncé (UTF-8 par défaut).
    pub fn text(&self) -> String {
        let content_type = self.header("content-type").unwrap_or_default().to_lowercase();
        let charset = content_type.split(';').filter_map(|part| part.trim().strip_prefix("charset=")).next();
        let encoding = charset.and_then(|name| Encoding::for_label(name.trim_matches(['"', '\'']).as_bytes()));
        encoding.unwrap_or(encoding_rs::UTF_8).decode(&self.body).0.into_owned()
    }
}
