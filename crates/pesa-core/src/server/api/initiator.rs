use base64::{Engine, engine::general_purpose};
use rsa::{Pkcs1v15Encrypt, RsaPrivateKey, pkcs8::DecodePrivateKey};

use crate::{
    business::Business,
    business_operators::BusinessOperator,
    server::{ApiError, ApiState, MpesaError},
};

/// Loads a business by its short code, returning a public shortcode error when it is missing.
pub async fn find_business_by_short_code(
    state: &ApiState,
    short_code: &str,
    not_found_description: &str,
) -> Result<Business, ApiError> {
    Business::get_by_short_code(&state.context.db, short_code)
        .await
        .map_err(|error| {
            ApiError::new(
                MpesaError::InternalError,
                format!("An internal error occurred: {}", error),
            )
        })?
        .ok_or_else(|| ApiError::new(MpesaError::InvalidShortcode, not_found_description))
}

/// Finds an operator that belongs to the given business.
pub async fn find_business_operator(
    state: &ApiState,
    business_id: u32,
    username: &str,
) -> Result<BusinessOperator, ApiError> {
    BusinessOperator::find_by_business(&state.context.db, username.to_string(), business_id)
        .await
        .map_err(|error| {
            ApiError::new(
                MpesaError::InvalidCredentials,
                format!("An internal error occurred: {}", error),
            )
        })?
        .ok_or_else(|| {
            ApiError::new(
                MpesaError::InvalidCredentials,
                "Initiator username not found",
            )
        })
}

/// Loads the sandbox RSA private key used to decrypt initiator security credentials.
pub async fn load_private_key(state: &ApiState) -> Result<RsaPrivateKey, ApiError> {
    let settings = state.context.settings.get().await;
    let private_key = settings
        .encryption_keys
        .ok_or_else(|| {
            ApiError::new(
                MpesaError::InternalError,
                "Settings app public and private keys have not been initialized",
            )
        })?
        .private_key;

    RsaPrivateKey::from_pkcs8_pem(&private_key).map_err(|error| {
        ApiError::new(
            MpesaError::InternalError,
            format!("Failed to load private key {}", error),
        )
    })
}

/// Decodes and decrypts a base64 encoded `SecurityCredential` value.
pub fn decrypt_security_credential(
    private_key: &RsaPrivateKey,
    security_credential: &str,
) -> Result<Vec<u8>, ApiError> {
    let decoded = general_purpose::STANDARD
        .decode(security_credential)
        .map_err(|error| {
            ApiError::new(
                MpesaError::InternalError,
                format!("Failed to decode security credential base64: {}", error),
            )
        })?;

    private_key
        .decrypt(Pkcs1v15Encrypt, &decoded)
        .map_err(|error| {
            ApiError::new(
                MpesaError::InvalidCredentials,
                format!("Failed to decrypt SecurityCredential: {}", error),
            )
        })
}

/// Validates an initiator `SecurityCredential` against the operator's password.
pub async fn validate_security_credential(
    state: &ApiState,
    operator: &BusinessOperator,
    security_credential: &str,
) -> Result<(), ApiError> {
    let private_key = load_private_key(state).await?;
    let decrypted = decrypt_security_credential(&private_key, security_credential)?;

    if decrypted != operator.password.as_bytes() {
        return Err(ApiError::new(
            MpesaError::InvalidCredentials,
            "Invalid SecurityCredential",
        ));
    }

    Ok(())
}

/// Resolves an operator for a business and validates the request's `SecurityCredential`.
pub async fn validate_initiator(
    state: &ApiState,
    business_id: u32,
    username: &str,
    security_credential: &str,
) -> Result<BusinessOperator, ApiError> {
    let operator = find_business_operator(state, business_id, username).await?;
    validate_security_credential(state, &operator, security_credential).await?;
    Ok(operator)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::models::EncryptionKeys;

    fn test_private_key() -> RsaPrivateKey {
        let keys = EncryptionKeys::init().expect("encryption keys should initialize");
        RsaPrivateKey::from_pkcs8_pem(&keys.private_key).expect("private key should decode")
    }

    fn encrypt_credential(private_key: &RsaPrivateKey, password: &str) -> String {
        let public_key = private_key.to_public_key();
        let mut rng = rand::thread_rng();
        let encrypted = public_key
            .encrypt(&mut rng, Pkcs1v15Encrypt, password.as_bytes())
            .expect("password should encrypt");
        general_purpose::STANDARD.encode(encrypted)
    }

    #[test]
    fn decrypt_security_credential_returns_plaintext() {
        let private_key = test_private_key();
        let credential = encrypt_credential(&private_key, "operator-password");

        let decrypted = decrypt_security_credential(&private_key, &credential).unwrap();

        assert_eq!(decrypted, b"operator-password");
    }

    #[test]
    fn decrypt_security_credential_rejects_invalid_base64() {
        let private_key = test_private_key();

        let error = decrypt_security_credential(&private_key, "not-base64!!").unwrap_err();

        assert!(matches!(error.mpesa_error, MpesaError::InternalError));
    }

    #[test]
    fn decrypt_security_credential_rejects_invalid_ciphertext() {
        let private_key = test_private_key();
        let credential = general_purpose::STANDARD.encode(b"not encrypted with the key");

        let error = decrypt_security_credential(&private_key, &credential).unwrap_err();

        assert!(matches!(error.mpesa_error, MpesaError::InvalidCredentials));
    }
}
