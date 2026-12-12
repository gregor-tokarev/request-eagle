use std::collections::BTreeSet;

use collection::{Collection, Entry, directory_name};
use environment::{Environment, VariableResolver};
use request::{
    Auth, AuthLocation, Body, Field, HttpRequest, OAuth2ClientAuthentication, OAuth2Grant, Request,
    RequestScripts,
};
use serde_json::{Map, Value, json};

const SCHEMA: &str = "https://schema.getpostman.com/json/collection/v2.1.0/collection.json";

pub(super) struct Export {
    pub(super) filename: String,
    pub(super) document: Value,
    pub(super) omissions: Omissions,
}

impl Export {
    pub(super) fn collection(collection: &Collection) -> Self {
        let name = directory_name(&collection.path);
        let mut omissions = Omissions::default();
        let mut variables: Vec<_> = collection.local_env().entries.iter().collect();
        variables.sort_unstable_by_key(|(key, _)| *key);
        let variables: Vec<_> = variables
            .into_iter()
            .map(|(key, value)| {
                let value = omissions.variable(value, collection.local_env().secrets.contains(key));
                json!({"key": key, "value": value})
            })
            .collect();
        let mut document = json!({
            "info": {"name": name, "schema": SCHEMA},
            "variable": variables,
            "event": scripts(collection.scripts()),
            "item": omissions.items(&collection.entries, collection),
        });
        if let Some(auth) = omissions.auth(collection.auth(), collection.local_env()) {
            document["auth"] = auth;
        }

        Self {
            filename: format!("{name}.postman_collection.json"),
            document,
            omissions,
        }
    }

    pub(super) fn environment(
        name: &str,
        variables: &[(String, String)],
        secrets: &BTreeSet<String>,
    ) -> Self {
        let mut omissions = Omissions::default();
        let values: Vec<_> = variables
            .iter()
            .map(|(key, value)| {
                let secret = secrets.contains(key);
                json!({
                    "key": key,
                    "value": omissions.variable(value, secret),
                    "type": if secret { "secret" } else { "default" },
                    "enabled": true,
                })
            })
            .collect();

        Self {
            filename: format!("{name}.postman_environment.json"),
            document: json!({
                "id": uuid::Uuid::new_v4().to_string(),
                "name": name,
                "values": values,
                "_postman_variable_scope": "environment",
            }),
            omissions,
        }
    }
}

#[derive(Default)]
pub(super) struct Omissions {
    skipped: usize,
    request_settings: usize,
    file_bodies: usize,
    jwt_auth: usize,
    redacted: usize,
    variable_schemes: usize,
    variable_credentials: usize,
    dotted_path_variables: usize,
}

impl Omissions {
    pub(super) fn messages(&self) -> impl Iterator<Item = String> {
        [
            (self.skipped, "Skipped gRPC or WebSocket requests"),
            (
                self.request_settings,
                "Requests missing timeout or cookie overrides",
            ),
            (self.file_bodies, "Requests that need body files reattached"),
            (self.jwt_auth, "Skipped JWT auth configurations"),
            (self.redacted, "Cleared credential or secret values"),
            (
                self.variable_schemes,
                "Check the scheme for URLs starting with a variable",
            ),
            (
                self.variable_credentials,
                "Check credential names that depend on variables",
            ),
            (
                self.dotted_path_variables,
                "Rename path variables with dots before sending in Postman",
            ),
        ]
        .into_iter()
        .filter(|(count, _)| *count > 0)
        .map(|(count, message)| format!("{message} ({count})."))
    }

    fn variable<'a>(&mut self, value: &'a str, secret: bool) -> &'a str {
        if secret { self.clear(value) } else { value }
    }

    fn clear(&mut self, value: &str) -> &'static str {
        self.redacted += usize::from(!value.is_empty());
        ""
    }

    fn credential<'a>(&mut self, value: &'a str) -> &'a str {
        if is_reference(value) {
            value
        } else {
            self.clear(value)
        }
    }

    fn items(&mut self, entries: &[Entry], collection: &Collection) -> Vec<Value> {
        entries
            .iter()
            .filter_map(|entry| match entry {
                Entry::Directory(folder) => Some(json!({
                    "name": folder.name,
                    "item": self.items(&folder.entries, collection),
                })),
                Entry::File(file) => match &file.request {
                    Request::Http(request) => Some(self.http(&file.name, request, collection)),
                    Request::Grpc(_) | Request::WebSocket(_) => {
                        self.skipped += 1;
                        None
                    }
                },
            })
            .collect()
    }

    fn http(&mut self, name: &str, request: &HttpRequest, collection: &Collection) -> Value {
        let mut request = request.clone().prepare_for_send();
        self.apply_default_scheme(&mut request.path, collection.local_env());
        request.inline_query();

        let effective_auth = if request.auth.is_inherit() {
            collection.auth()
        } else {
            &request.auth
        };
        let mut lookup = CredentialLookup::new(effective_auth, collection.local_env());
        self.variable_credentials += usize::from(lookup.has_variable_name());
        let headers: Vec<_> = request
            .headers
            .iter()
            .map(|field| {
                let sensitive = lookup.field(AuthLocation::Header, &field.key, field.enabled);
                field_json(field, self.header_value(&field.value, sensitive))
            })
            .collect();
        let mut exported = json!({
            "method": request.method.as_str(),
            "url": self.url(&request, &mut lookup),
            "header": headers,
        });
        // Postman's auth helper can overwrite a request's own credential.
        let exported_auth = if lookup.overridden {
            &Auth::None
        } else {
            &request.auth
        };
        if let Some(auth) = self.auth(exported_auth, collection.local_env()) {
            exported["auth"] = auth;
        }
        if let Some(body) = &request.body {
            exported["body"] = self.body(body);
        }

        let settings = &request.settings;
        let mut behavior = Map::new();
        if let Some(follow) = settings.follow_redirects {
            behavior.insert("followRedirects".into(), json!(follow));
        }
        if let Some(verify) = settings.verify_certificates {
            behavior.insert("strictSSL".into(), json!(verify));
        }
        self.request_settings +=
            usize::from(settings.timeout_ms.is_some() || !settings.send_cookies);

        let mut item =
            json!({"name": name, "request": exported, "event": scripts(&request.scripts)});
        if !behavior.is_empty() {
            item["protocolProfileBehavior"] = Value::Object(behavior);
        }
        item
    }

    fn apply_default_scheme(&mut self, url: &mut String, environment: &Environment) {
        let Some(reference) = url.strip_prefix("{{").and_then(|url| url.split_once("}}")) else {
            return;
        };
        if !split_scheme(url).0.is_empty() {
            return;
        }
        let name = reference.0.trim();
        let value = environment.resolve(name).filter(|value| {
            !value.trim().is_empty() && !value.contains("{{") && !environment.secrets.contains(name)
        });
        match value {
            Some(value) if split_scheme(value.trim()).0.is_empty() => {
                url.insert_str(0, "https://");
                self.variable_schemes += 1;
            }
            Some(_) => {}
            None => self.variable_schemes += 1,
        }
    }

    fn header_value<'a>(&mut self, value: &'a str, sensitive: bool) -> &'a str {
        if sensitive
            && !value.split_once(' ').is_some_and(|(scheme, value)| {
                (scheme.eq_ignore_ascii_case("basic") || scheme.eq_ignore_ascii_case("bearer"))
                    && is_reference(value)
            })
        {
            self.credential(value)
        } else {
            value
        }
    }

    fn redacted_url(&mut self, raw: &str, lookup: &mut CredentialLookup<'_>) -> String {
        // Drop userinfo while keeping templated hosts and original URL escapes.
        let raw = raw.trim();
        let (scheme, address) = split_scheme(raw);
        let mut raw = match lookup.authority(address).rsplit_once('@') {
            Some((userinfo, _)) => {
                self.clear(userinfo);
                format!("{scheme}{}", &address[userinfo.len() + 1..])
            }
            None => raw.to_owned(),
        };
        self.variable_query(&mut raw, lookup);
        let mut query = request::query_params(&raw);
        // Reference detection uses the original bytes. Encoded braces are literal.
        let original_values = raw
            .split('#')
            .next()
            .and_then(|url| url.split_once('?'))
            .into_iter()
            .flat_map(|(_, query)| query.split('&'))
            .filter(|pair| !pair.is_empty())
            .map(|pair| pair.split_once('=').map_or("", |(_, value)| value));
        let mut changed = false;
        for ((key, value), original) in query.iter_mut().zip(original_values) {
            if lookup.field(AuthLocation::Query, key, true) && self.credential(original) != original
            {
                value.clear();
                changed = true;
            }
        }
        if changed {
            request::with_query_params(&raw, &query)
        } else {
            raw
        }
    }

    // A variable may start the query before the first literal '?', as in
    // {{endpoint}}&token=secret. Check the expanded names, but edit only
    // the original text so a resolved value never enters the export.
    fn variable_query(&mut self, raw: &mut String, lookup: &mut CredentialLookup<'_>) {
        let end = raw.find(['?', '#']).unwrap_or(raw.len());
        let path = &raw[..end];
        if !path.contains("{{") {
            return;
        }
        let mut in_query = false;
        let mut output = String::new();
        for (index, part) in path.split('&').enumerate() {
            if index > 0 {
                output.push('&');
            }
            let (key, value) = part.split_once('=').unwrap_or((part, ""));
            let mut resolved = lookup.resolver.resolve(key).unwrap_or_else(|_| key.into());
            if in_query {
                resolved.insert(0, '?');
            }
            in_query |= resolved.contains('?');
            // The expansion can include several pairs. Only the last one
            // can have a literal value appended to it in this part.
            let mut sensitive = false;
            for (key, _) in request::query_params(&resolved) {
                sensitive = lookup.field(AuthLocation::Query, &key, true);
            }
            if !sensitive {
                output.push_str(part);
                continue;
            }
            // If the variable supplies the '=' too, even a suffix without
            // a literal '=' is part of the credential.
            let value = if resolved
                .rsplit(['?', '&'])
                .next()
                .is_some_and(|pair| pair.contains('='))
            {
                part.split_once("}}").map_or(value, |(_, suffix)| suffix)
            } else {
                value
            };
            output.push_str(&part[..part.len() - value.len()]);
            output.push_str(self.credential(value));
        }
        raw.replace_range(..end, &output);
    }

    fn url(&mut self, request: &HttpRequest, lookup: &mut CredentialLookup<'_>) -> Value {
        let raw = self.redacted_url(&request.path, lookup);
        self.dotted_path_variables += request::path_variables(&raw)
            .filter(|(_, name)| name.contains('.'))
            .count();
        if request.query.is_empty() && request.path_variables.is_empty() {
            // The Postman SDK parses string URLs into fields itself.
            return json!(raw);
        }

        // Postman uses the component fields for object URLs. Eagle uses raw
        // to keep the original escaping when the file is imported again.
        let mut url = json!({"raw": raw});
        let (address, fragment) = raw.split_once('#').unwrap_or((&raw, ""));
        if raw.contains('#') {
            url["hash"] = json!(fragment);
        }
        let (address, query) = address.split_once('?').unwrap_or((address, ""));
        let (scheme, address) = split_scheme(address);
        if let Some(protocol) = scheme.strip_suffix("://") {
            url["protocol"] = json!(protocol);
        }
        let (authority, path) = match address.split_once('/') {
            Some((authority, path)) => {
                url["path"] = json!(path.split('/').collect::<Vec<_>>());
                (authority, path)
            }
            None => (address, ""),
        };
        let (host, port) = authority
            .rsplit_once(':')
            .filter(|(host, port)| !port.is_empty() && (!host.contains('[') || host.ends_with(']')))
            .unwrap_or((authority, ""));
        url["host"] = json!(host);
        if !port.is_empty() {
            url["port"] = json!(port);
        }

        let mut params: Vec<_> = query
            .split('&')
            .filter(|item| !item.is_empty())
            .map(|item| {
                let (key, value) = item
                    .split_once('=')
                    .map_or((item, None), |(key, value)| (key, Some(value)));
                json!({"key": key, "value": value})
            })
            .collect();
        params.extend(request.query.iter().map(|field| {
            let sensitive = lookup.field(AuthLocation::Query, &field.key, field.enabled);
            let value = if sensitive {
                self.credential(&field.value)
            } else {
                &field.value
            };
            field_json(field, value)
        }));
        url["query"] = json!(params);

        if !path.is_empty() {
            url["variable"] = json!(
                request
                    .path_variables
                    .iter()
                    .map(|(key, value)| {
                        let value = if value.contains("{{") {
                            value.clone()
                        } else {
                            request::escape_path_variable(value)
                        };
                        json!({"key": key, "value": value})
                    })
                    .collect::<Vec<_>>()
            );
        }
        url
    }

    fn body(&mut self, body: &Body) -> Value {
        match body {
            Body::Raw { language, text } => json!({
                "mode": "raw",
                "raw": text,
                "options": {"raw": {"language": language}},
            }),
            Body::UrlEncoded { fields } => json!({
                "mode": "urlencoded",
                "urlencoded": fields.iter().map(|(key, value)| json!({"key": key, "value": value})).collect::<Vec<_>>(),
            }),
            Body::Multipart { parts } => {
                self.file_bodies += usize::from(parts.iter().any(|part| part.file));
                let parts: Vec<_> = parts
                    .iter()
                    .map(|part| {
                        if part.file {
                            json!({"key": part.name, "type": "file", "src": null})
                        } else {
                            json!({"key": part.name, "type": "text", "value": part.value})
                        }
                    })
                    .collect();
                json!({"mode": "formdata", "formdata": parts})
            }
            Body::Binary { .. } => {
                self.file_bodies += 1;
                json!({"mode": "file", "file": {"src": null}})
            }
        }
    }

    fn auth(&mut self, auth: &Auth, environment: &Environment) -> Option<Value> {
        // Credentials on an OAuth endpoint don't override the request's auth.
        let mut endpoint = CredentialLookup::new(&Auth::None, environment);
        let (kind, entries) = match auth {
            Auth::Inherit => return None,
            Auth::None => return Some(json!({"type": "noauth"})),
            Auth::ApiKey(auth) => (
                "apikey",
                vec![
                    parameter("key", &auth.key),
                    parameter("value", self.credential(&auth.value)),
                    parameter(
                        "in",
                        match auth.add_to {
                            AuthLocation::Header => "header",
                            AuthLocation::Query => "query",
                        },
                    ),
                ],
            ),
            Auth::Bearer(auth) => (
                "bearer",
                vec![parameter("token", self.credential(&auth.token))],
            ),
            Auth::Basic(credentials) | Auth::Digest(credentials) => (
                if matches!(auth, Auth::Basic(_)) {
                    "basic"
                } else {
                    "digest"
                },
                vec![
                    parameter("username", self.credential(&credentials.username)),
                    parameter("password", self.credential(&credentials.password)),
                ],
            ),
            Auth::OAuth1(auth) => (
                "oauth1",
                vec![
                    parameter("signatureMethod", auth.signature_method.label()),
                    parameter("consumerKey", self.credential(&auth.consumer_key)),
                    parameter("consumerSecret", self.credential(&auth.consumer_secret)),
                    parameter("token", self.credential(&auth.access_token)),
                    parameter("tokenSecret", self.credential(&auth.token_secret)),
                    parameter("privateKey", self.credential(&auth.private_key)),
                    parameter(
                        "callback",
                        &self.redacted_url(&auth.callback_url, &mut endpoint),
                    ),
                    parameter("verifier", self.credential(&auth.verifier)),
                    parameter("realm", &auth.realm),
                    flag("addParamsToHeader", auth.add_to == AuthLocation::Header),
                ],
            ),
            Auth::OAuth2(auth) => (
                "oauth2",
                vec![
                    parameter("accessToken", self.credential(&auth.access_token)),
                    parameter("headerPrefix", &auth.header_prefix),
                    parameter(
                        "addTokenTo",
                        match auth.add_to {
                            AuthLocation::Header => "header",
                            AuthLocation::Query => "queryParams",
                        },
                    ),
                    parameter(
                        "grant_type",
                        match auth.grant_type {
                            OAuth2Grant::AuthorizationCode if auth.pkce => {
                                "authorization_code_with_pkce"
                            }
                            OAuth2Grant::AuthorizationCode => "authorization_code",
                            OAuth2Grant::ClientCredentials => "client_credentials",
                            OAuth2Grant::Password => "password_credentials",
                        },
                    ),
                    parameter("authUrl", &self.redacted_url(&auth.auth_url, &mut endpoint)),
                    parameter(
                        "accessTokenUrl",
                        &self.redacted_url(&auth.token_url, &mut endpoint),
                    ),
                    parameter(
                        "redirect_uri",
                        &self.redacted_url(&auth.callback_url, &mut endpoint),
                    ),
                    parameter("clientId", self.credential(&auth.client_id)),
                    parameter("clientSecret", self.credential(&auth.client_secret)),
                    parameter("scope", &auth.scope),
                    parameter("username", self.credential(&auth.username)),
                    parameter("password", self.credential(&auth.password)),
                    parameter(
                        "client_authentication",
                        match auth.client_authentication {
                            OAuth2ClientAuthentication::Body => "body",
                            OAuth2ClientAuthentication::Header => "header",
                        },
                    ),
                ],
            ),
            Auth::AwsSignature(auth) => (
                "awsv4",
                vec![
                    parameter("accessKey", self.credential(&auth.access_key)),
                    parameter("secretKey", self.credential(&auth.secret_key)),
                    parameter("sessionToken", self.credential(&auth.session_token)),
                    parameter("region", &auth.region),
                    parameter("service", &auth.service),
                    flag("addAuthDataToQuery", auth.add_to == AuthLocation::Query),
                ],
            ),
            Auth::Jwt(_) => {
                self.jwt_auth += 1;
                return Some(json!({"type": "noauth"}));
            }
        };
        Some(json!({"type": kind, (kind): entries}))
    }
}

struct CredentialLookup<'a> {
    resolver: VariableResolver<'a>,
    configured: Option<(AuthLocation, &'a str)>,
    resolved: Option<String>,
    overridden: bool,
}

impl<'a> CredentialLookup<'a> {
    fn new(auth: &'a Auth, environment: &'a Environment) -> Self {
        let mut resolver = VariableResolver::new(&environment.entries);
        let configured = auth.credential_name();
        let resolved = configured
            .filter(|(_, name)| name.contains("{{"))
            .and_then(|(_, name)| resolver.resolve(name).ok());
        Self {
            resolver,
            configured,
            resolved,
            overridden: false,
        }
    }

    // A variable can supply the end of the authority. A later '@' belongs
    // to the path or query, e.g. {{endpoint}}&email=a@example.org.
    fn authority<'b>(&mut self, address: &'b str) -> &'b str {
        let authority = address.split(['/', '?', '#']).next().unwrap_or_default();
        let mut end = 0;
        for part in authority.split_inclusive("}}") {
            end += part.len();
            if part.contains("{{")
                && self
                    .resolver
                    .resolve(part)
                    .is_ok_and(|expanded| split_scheme(&expanded).1.contains(['/', '?', '#']))
            {
                break;
            }
        }
        &authority[..end]
    }

    fn has_variable_name(&self) -> bool {
        self.configured.is_some_and(|(_, key)| key.contains("{{"))
    }

    fn field(&mut self, location: AuthLocation, key: &str, enabled: bool) -> bool {
        let resolved = key.contains("{{").then(|| self.resolver.resolve(key).ok());
        let effective = resolved.as_ref().and_then(Option::as_deref).unwrap_or(key);
        let matches = self.configured.is_some_and(|(target, name)| {
            target == location
                && [Some(name), self.resolved.as_deref()]
                    .into_iter()
                    .flatten()
                    .any(|name| {
                        location.credential_matches(name, key)
                            || location.credential_matches(name, effective)
                    })
        });
        self.overridden |= enabled && matches;
        matches
            || matches!(resolved, Some(None))
            || match location {
                AuthLocation::Header => matches!(
                    effective.trim().to_ascii_lowercase().as_str(),
                    "authorization"
                        | "proxy-authorization"
                        | "cookie"
                        | "x-api-key"
                        | "api-key"
                        | "x-auth-token"
                        | "x-amz-security-token"
                ),
                AuthLocation::Query => is_sensitive_query(effective),
            }
    }
}

fn is_sensitive_query(key: &str) -> bool {
    matches!(
        key.to_ascii_lowercase().as_str(),
        "access_token"
            | "api_key"
            | "apikey"
            | "token"
            | "client_secret"
            | "x-amz-credential"
            | "x-amz-security-token"
            | "x-amz-signature"
    )
}

fn split_scheme(url: &str) -> (&str, &str) {
    match url.split_once("://") {
        Some((scheme, address))
            if !scheme.is_empty()
                && (is_reference(scheme)
                    || scheme
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"+-.".contains(&b))) =>
        {
            (&url[..scheme.len() + 3], address)
        }
        _ => ("", url),
    }
}

fn is_reference(value: &str) -> bool {
    value
        .strip_prefix("{{")
        .and_then(|value| value.strip_suffix("}}"))
        .is_some_and(|name| {
            !name.starts_with('!') && !name.trim().is_empty() && !name.contains(['{', '}'])
        })
}

fn field_json(field: &Field, value: &str) -> Value {
    json!({
        "key": field.key,
        "value": value,
        "disabled": !field.enabled,
        "description": field.description,
    })
}

fn scripts(scripts: &RequestScripts) -> Vec<Value> {
    [
        ("prerequest", &scripts.pre_request),
        ("test", &scripts.post_response),
    ]
    .into_iter()
    .filter(|(_, source)| !source.trim().is_empty())
    .map(|(listen, source)| {
        json!({
            "listen": listen,
            "script": {"type": "text/javascript", "exec": source.split('\n').collect::<Vec<_>>()},
        })
    })
    .collect()
}

fn parameter(key: &str, value: &str) -> Value {
    json!({"key": key, "value": value, "type": "string"})
}

fn flag(key: &str, value: bool) -> Value {
    json!({"key": key, "value": value, "type": "boolean"})
}
