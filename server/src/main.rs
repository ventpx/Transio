//! Run the Transio API independently of the desktop window.
use std::{env, net::Ipv4Addr, path::PathBuf};
use tokio::net::TcpListener;
use transio_server::{ServerConfig, serve};
use transio_services::Provider;

const HELP: &str = "Usage: transio-server [--port PORT] [--dictionary FILE.mdx]...\n\
    Optional OpenAI-compatible stream: --openai-url URL --model NAME [--key-env VARIABLE]\n\
    Optional Google Cloud Translation: set TRANSIO_GOOGLE_API_KEY\n\
    Optional Ollama: --ollama-url BASE_URL --model NAME\n\
    macOS only: --apple-dictionary and/or --apple-translation\n\
    Listens on 127.0.0.1 only. The default port is 8080. Press Ctrl-C to stop.";

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut config = ServerConfig::default();
    if let Some(api_key) = env::var("TRANSIO_GOOGLE_API_KEY")
        .ok()
        .filter(|key| !key.trim().is_empty())
    {
        config
            .providers
            .insert("Google".into(), Provider::Google { api_key });
    }
    config.providers.insert("Youdao".into(), Provider::Youdao);
    let mut port = 8080;
    let (mut endpoint, mut model, mut key_var) = (None, None, None);
    let mut ollama = None;
    let mut args = env::args().skip(1);
    while let Some(flag) = args.next() {
        if matches!(flag.as_str(), "--help" | "-h") {
            println!("{HELP}");
            return Ok(());
        }
        #[cfg(target_os = "macos")]
        if flag == "--apple-dictionary" {
            config.apple_dictionary = true;
            continue;
        }
        #[cfg(target_os = "macos")]
        if flag == "--apple-translation" {
            config.apple_translation = true;
            continue;
        }
        let value = args
            .next()
            .ok_or_else(|| format!("Missing value for {flag}\n{HELP}"))?;
        match flag.as_str() {
            "--port" => port = value.parse::<u16>()?,
            "--dictionary" => config.dictionaries.push(PathBuf::from(value)),
            "--openai-url" => endpoint = Some(value),
            "--ollama-url" => ollama = Some(value),
            "--model" => model = Some(value),
            "--key-env" => key_var = Some(value),
            _ => return Err(format!("Unknown option {flag}\n{HELP}").into()),
        }
    }
    if let Some(base_url) = ollama {
        if endpoint.is_some() || key_var.is_some() {
            return Err("Choose either --ollama-url or --openai-url and its credentials.".into());
        }
        config.providers.insert(
            "Ollama".into(),
            Provider::Ollama {
                base_url,
                model: model.ok_or("--model is required with --ollama-url")?,
            },
        );
    } else if endpoint.is_some() || model.is_some() || key_var.is_some() {
        let key = key_var.map(env::var).transpose()?.unwrap_or_default();
        let provider = Provider::OpenAi {
            endpoint: endpoint.ok_or("--openai-url is required with --model")?,
            model: model.ok_or("--model is required with --openai-url")?,
            api_key: key,
        };
        config
            .providers
            .insert("OpenAI".to_owned(), provider.clone());
        config.providers.insert("CustomOpenAI".to_owned(), provider);
    }
    for file in &config.dictionaries {
        transio_mdict::Dictionary::open(file)?;
    }
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await?;
    println!("Transio HTTP server at http://{}", listener.local_addr()?);
    serve(listener, config, async {
        let _ = tokio::signal::ctrl_c().await;
    })
    .await?;
    Ok(())
}
