//! The models that a key can use. The listing requires a valid key, so it also
//! checks one.
use crate::{VERSION_HEADER, fail};
use phenix_graph::Failure;
use phenix_provider::{
    CredentialVerification, CredentialVerifier, ModelDiscovery, ModelListing, ObservationContext,
};
use phenix_provider_sse::{Error, Request, get_json};

pub(crate) struct Catalog {
    pub route: String,
}

impl Catalog {
    /// `None` if Anthropic rejects the key.
    fn observe(
        &self,
        context: ObservationContext<'_>,
    ) -> Result<Option<Vec<ModelListing>>, Failure> {
        let target = context.authority.target(&self.route)?;
        let mut headers = target.authorize()?.into_headers();
        headers.push(VERSION_HEADER.to_owned().into());
        let headers: Vec<_> = headers.iter().map(|value| value.as_str()).collect();
        // The largest page. The default one leaves models out.
        let endpoint = format!("{}?limit=1000", target.url());
        match get_json(
            Request {
                endpoint: &endpoint,
                body: b"",
                headers: &headers,
                timeout: context.limits.timeout,
                response_bytes: context.limits.response_bytes,
            },
            context.cancelled,
        ) {
            Ok(body) => phenix_provider::parse_models(&body, crate::MESSAGES).map(Some),
            Err(Error::Status(401)) => Ok(None),
            Err(error) => Err(Failure::external(format!("Anthropic {error}"), error)),
        }
    }
}

impl CredentialVerifier for Catalog {
    fn verify(&self, context: ObservationContext<'_>) -> Result<CredentialVerification, Failure> {
        Ok(match self.observe(context)? {
            Some(_) => CredentialVerification::Accepted,
            None => CredentialVerification::Rejected,
        })
    }
}

impl ModelDiscovery for Catalog {
    fn discover(&self, context: ObservationContext<'_>) -> Result<Vec<String>, Failure> {
        let models = self.listings(context)?;
        Ok(models.into_iter().map(|model| model.id).collect())
    }

    fn listings(&self, context: ObservationContext<'_>) -> Result<Vec<ModelListing>, Failure> {
        self.observe(context)?
            .ok_or_else(|| fail("Anthropic authentication required"))
    }
}
