//! AtomicDesk -> atomicbio: inventario da maquina (2026-12-21).
//!
//! Modulo proprio do fork (regra do fork: o minimo no codigo original; aqui so
//! entra uma chamada em `rendezvous_mediator::start_all`). Roda no servico
//! instalado (Windows) e, a cada `atomicbio-intervalo` minutos (padrao 5),
//! manda para `POST <atomicbio-url>` (o projeto_pnl_api, rota
//! `/atomicdesk/publico/heartbeat`) o mesmo JSON do coletor PowerShell
//! (`tools/atomicdesk-coletor.ps1`): hostname, Windows, memoria, discos, numero
//! de serie da BIOS, IP/MAC e o ID deste AtomicDesk. A API casa a maquina com o
//! patrimonio ou a deixa como "nao identificada" para validacao.
//!
//! Configuracao (sem nada configurado o modulo fica parado):
//! - `atomicbio-url`   : URL completa do heartbeat
//! - `atomicbio-token` : token do coletor (tela de Patrimonios > Token do coletor),
//!   vai no header `x-atomicdesk-token`
//! - `atomicbio-intervalo` : minutos entre envios (1..=60, padrao 5)
//!
//! Definidas por `AtomicDesk.exe --option <chave> <valor>` (admin) ou embutidas
//! no build pelas variaveis ATOMICDESK_ATOMICBIO_URL / ATOMICDESK_ATOMICBIO_TOKEN
//! (secrets do GitHub Actions). Nao e configuracao de seguranca do acesso
//! remoto: so diz para onde o inventario vai.
//!
//! So dados de saude/identificacao do equipamento - nada de tela, teclas ou
//! arquivos (principio 5 da arquitetura).

use std::{
    net::UdpSocket,
    sync::{
        atomic::{AtomicBool, Ordering},
        OnceLock,
    },
    time::Duration,
};

use hbb_common::{
    config::Config,
    log,
    sysinfo::{Disks, System},
    tokio,
};
use serde_json::{json, Value};

const OPCAO_URL: &str = "atomicbio-url";
const OPCAO_TOKEN: &str = "atomicbio-token";
// Texto da senha de suporte desta maquina. A senha permanente e guardada
// como hash e nao da para ler de volta, entao o texto fica aqui para o
// coletor poder reenviar ate o servidor registrar (a API grava uma vez so).
const OPCAO_SENHA: &str = "atomicbio-senha-suporte";
const OPCAO_INTERVALO: &str = "atomicbio-intervalo";
const INTERVALO_PADRAO_MIN: u64 = 5;
// Mesmo criterio do coletor PowerShell (-DiscoAlertaPct 10 / -DiscoAlertaGb 5)
const DISCO_ALERTA_PCT: f64 = 10.0;
const DISCO_ALERTA_GB: f64 = 5.0;

static INICIADO: AtomicBool = AtomicBool::new(false);

/// Dados que nao mudam enquanto o servico roda (BIOS / fabricante / modelo).
#[derive(Default, Clone)]
struct Hardware {
    numero_serie: String,
    fabricante: String,
    modelo: String,
}

static HARDWARE: OnceLock<Hardware> = OnceLock::new();

/// Arquivo `atomicbio.conf` ao lado do executavel instalado. Existe para que
/// um unico build atenda varias unidades: o tecnico leva o MSI mais um arquivo
/// de duas linhas com a URL e o token daquela unidade, em vez de precisarmos
/// gerar um binario por servidor. Formato `chave=valor`, `#` comenta a linha.
///
/// Nao e o `custom.txt` do RustDesk: aquele e verificado por assinatura contra
/// a chave publica deles e nao temos como assinar.
// O nome do produto e AtomicDesk, entao o arquivo por unidade e
// "atomicdesk.conf". "atomicbio.conf" continua sendo lido depois dele, porque
// e o nome que saiu nas primeiras builds com esse recurso.
const ARQUIVOS_CONF: [&str; 2] = ["atomicdesk.conf", "atomicbio.conf"];

/// Lido a cada consulta, de proposito: o tecnico instala o MSI e so depois
/// copia o arquivo, entao cache de leitura unica guardaria "vazio" e exigiria
/// reiniciar o servico. Sao poucos bytes a cada ciclo de minutos, e permite
/// corrigir a URL de uma maquina sem reinstalar nada.
fn do_arquivo(chave: &str) -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    let txt = ARQUIVOS_CONF
        .iter()
        .find_map(|nome| std::fs::read_to_string(dir.join(nome)).ok())?;
    for linha in txt.lines() {
        let linha = linha.trim();
        if linha.is_empty() || linha.starts_with('#') {
            continue;
        }
        let Some((k, v)) = linha.split_once('=') else {
            continue;
        };
        // As opcoes gravadas na maquina continuam com o prefixo "atomicbio-",
        // que e o nome interno; no arquivo aceitamos tambem "atomicdesk-", que
        // e como o produto se chama e o que o modelo da raiz usa.
        let k = k.trim();
        let alternativa = chave.strip_prefix("atomicbio-").map(|r| format!("atomicdesk-{r}"));
        let bate = k.eq_ignore_ascii_case(chave)
            || alternativa
                .as_deref()
                .is_some_and(|a| k.eq_ignore_ascii_case(a));
        if bate {
            let v = v.trim();
            if !v.is_empty() {
                return Some(v.to_owned());
            }
        }
    }
    None
}

/// Precedencia: arquivo da unidade > opcao gravada na maquina (--option) >
/// padrao embutido no build. O arquivo vem primeiro de proposito: ele e a
/// configuracao que o administrador entrega, e tem que ganhar de um valor
/// antigo que tenha sobrado numa maquina reinstalada.
/// Desinstalacao protegida pela senha de suporte desta maquina.
///
/// O desinstalador do Windows chama o proprio executavel
/// (`UninstallString = "<exe>" --uninstall`), entao a remocao pelo Painel de
/// Controle e por "Aplicativos e recursos" passa por aqui. Quem souber a senha
/// remove com `AtomicDesk.exe --uninstall <senha>`; a senha aparece no
/// patrimonio da maquina, no atomicbio.
///
/// Limite conhecido, para nao dar falsa sensacao de protecao: administrador da
/// maquina continua conseguindo remover por fora - parando o servico e
/// apagando a pasta - e consegue ler esta senha no proprio arquivo de
/// configuracao. Isto barra o usuario comum e a remocao acidental, nao um
/// administrador decidido. Para isso so com driver de kernel e processo
/// protegido, que exige registro como fornecedor de antivirus na Microsoft.
///
/// Maquina sem senha gravada (recem-instalada, ainda sem contato com o
/// servidor) desinstala normalmente: uma instalacao que deu errado nao pode
/// virar um programa que nao sai.
#[cfg(windows)]
pub fn pode_desinstalar(informada: Option<&str>) -> bool {
    let senha = Config::get_option(OPCAO_SENHA);
    let senha = senha.trim();
    if senha.is_empty() {
        return true;
    }
    if informada.map(str::trim) == Some(senha) {
        return true;
    }
    crate::platform::message_box(
        "Esta instalacao do AtomicDesk e gerenciada e so pode ser removida com a \
senha de suporte desta maquina.\n\nEla aparece no cadastro do patrimonio, no atomicbio, ao lado do ID do \
AtomicDesk.\n\nPara desinstalar, abra o Prompt de Comando como administrador e execute:\n\n    \"C:\\Program Files\\AtomicDesk\\AtomicDesk.exe\" --uninstall SENHA",
    );
    false
}

fn opcao(chave: &str, embutida: Option<&'static str>) -> String {
    if let Some(v) = do_arquivo(chave) {
        return v;
    }
    let v = Config::get_option(chave);
    if !v.trim().is_empty() {
        return v.trim().to_owned();
    }
    embutida.unwrap_or("").trim().to_owned()
}

fn url() -> String {
    opcao(OPCAO_URL, option_env!("ATOMICDESK_ATOMICBIO_URL"))
}

fn token() -> String {
    opcao(OPCAO_TOKEN, option_env!("ATOMICDESK_ATOMICBIO_TOKEN"))
}

/// Senha de suporte desta maquina. Na primeira execucao gera uma aleatoria,
/// grava como senha permanente e guarda o texto para os proximos heartbeats.
/// Vazio significa "nao consegui definir" - o servidor simplesmente nao recebe
/// o campo e a maquina segue com a senha de fabrica do build.
fn senha_suporte() -> String {
    let atual = Config::get_option(OPCAO_SENHA);
    if !atual.trim().is_empty() {
        return atual.trim().to_owned();
    }
    let nova = Config::get_auto_password(12);
    if Config::set_permanent_password_do_agente(&nova) {
        Config::set_option(OPCAO_SENHA.to_owned(), nova.clone());
        log::info!("atomicbio coletor: senha de suporte propria definida");
        nova
    } else {
        log::warn!("atomicbio coletor: falha ao definir a senha de suporte propria");
        String::new()
    }
}

fn intervalo() -> Duration {
    let min = opcao(OPCAO_INTERVALO, None)
        .trim()
        .parse::<u64>()
        .ok()
        .filter(|m| (1..=60).contains(m))
        .unwrap_or(INTERVALO_PADRAO_MIN);
    Duration::from_secs(min * 60)
}

/// Inicia o envio periodico (uma vez por processo). Chamado no servico.
pub fn start() {
    if INICIADO.swap(true, Ordering::SeqCst) {
        return;
    }
    tokio::spawn(async move {
        // espera o servico assentar (ID registrado no servidor)
        tokio::time::sleep(Duration::from_secs(30)).await;
        loop {
            let (u, t) = (url(), token());
            if !u.is_empty() && !t.is_empty() {
                enviar(u, t).await;
            }
            tokio::time::sleep(intervalo()).await;
        }
    });
}

async fn enviar(url: String, token: String) {
    let host = host_da_url(&url);
    let corpo = match tokio::task::spawn_blocking(move || coletar(&host)).await {
        Ok(v) => v,
        Err(e) => {
            log::warn!("atomicbio coletor: falha na coleta: {e}");
            return;
        }
    };
    let cabecalho = format!("x-atomicdesk-token: {token}");
    match crate::post_request(url, corpo.to_string(), &cabecalho).await {
        Ok(resp) => log::trace!("atomicbio coletor: enviado ({resp})"),
        // um aviso por ciclo (a cada N minutos), nao e laco rapido
        Err(e) => log::warn!("atomicbio coletor: falha no envio: {e}"),
    }
}

fn host_da_url(url: &str) -> String {
    let sem_esquema = url.split("://").nth(1).unwrap_or(url);
    let autoridade = sem_esquema.split('/').next().unwrap_or("");
    if autoridade.contains(':') {
        autoridade.to_owned()
    } else if url.starts_with("https") {
        format!("{autoridade}:443")
    } else {
        format!("{autoridade}:80")
    }
}

/// IP local usado para chegar no servidor da API (connect UDP nao envia nada).
fn ip_local(host: &str) -> Option<String> {
    let s = UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect(host).ok()?;
    let ip = s.local_addr().ok()?.ip();
    if ip.is_unspecified() || ip.is_loopback() {
        return None;
    }
    Some(ip.to_string())
}

fn mac() -> String {
    match mac_address::get_mac_address() {
        Ok(Some(m)) => m.to_string(),
        _ => String::new(),
    }
}

fn arredonda(v: f64, casas: i32) -> f64 {
    let f = 10f64.powi(casas);
    (v * f).round() / f
}

fn coletar(host: &str) -> Value {
    let mut sys = System::new();
    sys.refresh_memory();
    sys.refresh_cpu();

    let total = sys.total_memory();
    let usada = sys.used_memory();
    let mem_total_mb = total / 1024 / 1024;
    let mem_uso_pct = if total > 0 {
        arredonda(usada as f64 / total as f64 * 100.0, 1)
    } else {
        0.0
    };

    let mut discos = Vec::new();
    let mut disco_cheio = false;
    let lista = Disks::new_with_refreshed_list();
    for d in lista.list() {
        if d.is_removable() || d.total_space() == 0 {
            continue;
        }
        let total_gb = d.total_space() as f64 / 1024f64.powi(3);
        let livre_gb = d.available_space() as f64 / 1024f64.powi(3);
        let livre_pct = livre_gb / total_gb * 100.0;
        let cheio = livre_pct < DISCO_ALERTA_PCT || livre_gb < DISCO_ALERTA_GB;
        disco_cheio |= cheio;
        discos.push(json!({
            "unidade": d.mount_point().to_string_lossy().trim_end_matches('\\'),
            "total_gb": arredonda(total_gb, 2),
            "livre_gb": arredonda(livre_gb, 2),
            "livre_pct": arredonda(livre_pct, 1),
            "alerta_cheio": cheio,
        }));
    }

    let ip = ip_local(host);
    let rede = json!([{
        "descricao": "principal",
        "mac": mac(),
        "ips": ip.map(|i| vec![i]).unwrap_or_default(),
    }]);

    let hw = HARDWARE.get_or_init(ler_hardware).clone();
    let cpu = sys.cpus().first().map(|c| c.brand().trim().to_owned()).unwrap_or_default();
    let usuario = crate::platform::get_active_username();

    json!({
        "atomicdesk_id": Config::get_id(),
        "senha_suporte": senha_suporte(),
        "origem": "AGENTE",
        "versao_coletor": format!("agente-{}", crate::VERSION),
        "maquina": {
            "hostname": crate::common::hostname(),
            "usuario_logado": if usuario.eq_ignore_ascii_case("SYSTEM") { String::new() } else { usuario },
            "fabricante": hw.fabricante,
            "modelo": hw.modelo,
            "numero_serie": hw.numero_serie,
            "windows": sys.long_os_version().unwrap_or_default(),
            "windows_build": sys.kernel_version().unwrap_or_default(),
            "arquitetura": if cfg!(target_pointer_width = "64") { "64-bit" } else { "32-bit" },
        },
        "cpu": { "nome": cpu },
        "memoria": { "total_mb": mem_total_mb, "uso_pct": mem_uso_pct },
        "discos": discos,
        "rede": rede,
        "alertas": { "disco_cheio": disco_cheio },
    })
}

/// Serial da BIOS, fabricante e modelo (WMI via PowerShell, sem janela).
/// Lido uma vez por processo.
#[cfg(windows)]
fn ler_hardware() -> Hardware {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let script = "$b=Get-CimInstance Win32_BIOS;$c=Get-CimInstance Win32_ComputerSystem;\
                  Write-Output (\"$($b.SerialNumber)|$($c.Manufacturer)|$($c.Model)\")";
    let saida = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .creation_flags(CREATE_NO_WINDOW)
        .output();
    match saida {
        Ok(o) if o.status.success() => {
            let texto = String::from_utf8_lossy(&o.stdout);
            let mut partes = texto.trim().splitn(3, '|');
            Hardware {
                numero_serie: partes.next().unwrap_or("").trim().to_owned(),
                fabricante: partes.next().unwrap_or("").trim().to_owned(),
                modelo: partes.next().unwrap_or("").trim().to_owned(),
            }
        }
        Ok(o) => {
            log::warn!("atomicbio coletor: WMI retornou {}", o.status);
            Hardware::default()
        }
        Err(e) => {
            log::warn!("atomicbio coletor: falha ao ler WMI: {e}");
            Hardware::default()
        }
    }
}

#[cfg(not(windows))]
fn ler_hardware() -> Hardware {
    Hardware::default()
}

#[cfg(test)]
mod tests {
    use super::host_da_url;

    #[test]
    fn host_da_url_com_e_sem_porta() {
        assert_eq!(host_da_url("http://10.0.0.5:3334/atomicdesk/publico/heartbeat"), "10.0.0.5:3334");
        assert_eq!(host_da_url("https://api.exemplo.com/x"), "api.exemplo.com:443");
        assert_eq!(host_da_url("http://srv/x"), "srv:80");
    }
}
