# InkGames

Plataforma web de party games presenciais. Cada pessoa joga pelo celular; a TV ou o PC pode abrir a tela compartilhada. O servidor é um único processo Rust: site, API, WebSocket e SQLite no disco local.

A branch de testes é `dev`. O droplet não compila o app. A máquina local gera `dist/inkgames-release.tar.gz` com `./build.sh`, a tag vai para o GitHub com esse arquivo anexado, e o droplet só baixa e executa o pacote.

## Deploy de teste em um droplet

Use um droplet Ubuntu 24.04 com 1 GB de RAM. No firewall, libere só 22, 80 e 443. A porta 3000 fica fechada para a internet.

Os comandos abaixo assumem login como `root` no droplet. Troque `TAG` pela tag publicada, por exemplo `dev-2026-12-30`. A release precisa ter o arquivo `inkgames-release.tar.gz`.

### 1. Pacotes e usuário do serviço

O systemd sobe o app como `ink`. Esse usuário precisa existir antes de iniciar `inkgames.service`. Login como `root` não cria essa conta. Se `ink` faltar, o serviço sai com `status=217/USER`.

```bash
apt update
apt install -y curl tar nginx certbot python3-certbot-nginx ufw openssl

id ink >/dev/null 2>&1 || useradd --system --user-group --home-dir /opt/inkgames --shell /usr/sbin/nologin ink
id ink

ufw allow OpenSSH
ufw allow 80/tcp
ufw allow 443/tcp
ufw --force enable
```

Se o `useradd` disser que o grupo `ink` já existe:

```bash
useradd --system --gid ink --home-dir /opt/inkgames --shell /usr/sbin/nologin ink
id ink
```

### 2. Baixar e extrair a release

```bash
TAG=dev-2026-12-30

mkdir -p /opt/inkgames/data
cd /tmp
curl -L -o inkgames-release.tar.gz \
  "https://github.com/gvitorguimaraes/ink-games/releases/download/${TAG}/inkgames-release.tar.gz"

tar -xzf inkgames-release.tar.gz -C /opt/inkgames --strip-components=1
chmod +x /opt/inkgames/party-app
chown -R ink:ink /opt/inkgames
ls -l /opt/inkgames /opt/inkgames/site /opt/inkgames/site/pkg
```

O diretório precisa ter `party-app`, `site/` e `data/`. Não apague `data/`: ali ficam o SQLite, as salas e as perguntas.

### 3. Variáveis e systemd

Gere o token da API de perguntas e guarde o valor:

```bash
openssl rand -hex 32
```

Crie `/etc/inkgames.env`, trocando `cole-o-token-aqui` pelo token gerado:

```bash
tee /etc/inkgames.env >/dev/null <<'EOF'
PORT=3000
LEPTOS_OUTPUT_NAME=party-app
LEPTOS_SITE_ROOT=/opt/inkgames/site
LEPTOS_SITE_PKG_DIR=pkg
LEPTOS_SITE_ADDR=127.0.0.1:3000
DATABASE_PATH=/opt/inkgames/data/party.sqlite
X_API_TOKEN=cole-o-token-aqui
RUST_LOG=info
EOF
chmod 600 /etc/inkgames.env
```

Crie `/etc/systemd/system/inkgames.service`:

```bash
tee /etc/systemd/system/inkgames.service >/dev/null <<'EOF'
[Unit]
Description=InkGames
After=network.target

[Service]
User=ink
Group=ink
WorkingDirectory=/opt/inkgames
EnvironmentFile=/etc/inkgames.env
ExecStart=/opt/inkgames/party-app
Restart=on-failure
RestartSec=3

[Install]
WantedBy=multi-user.target
EOF

systemctl daemon-reload
systemctl enable --now inkgames
systemctl status inkgames --no-pager
curl -fsS http://127.0.0.1:3000/healthz
```

O `healthz` precisa responder `ok`. Se o serviço falhar:

```bash
journalctl -u inkgames -n 50 --no-pager
```

### 4. Nginx na frente

Sem domínio, o Nginx atende pelo IP do droplet:

```bash
tee /etc/nginx/sites-available/inkgames >/dev/null <<'EOF'
server {
    listen 80 default_server;
    server_name _;

    location / {
        proxy_pass http://127.0.0.1:3000;
        proxy_http_version 1.1;
        proxy_set_header Host $host;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
        proxy_set_header X-Forwarded-Proto $scheme;
        proxy_set_header Upgrade $http_upgrade;
        proxy_set_header Connection "upgrade";
        proxy_read_timeout 3600s;
    }
}
EOF

ln -sfn /etc/nginx/sites-available/inkgames /etc/nginx/sites-enabled/inkgames
rm -f /etc/nginx/sites-enabled/default
nginx -t
systemctl reload nginx
```

Abra `http://IP_DO_DROPLET`. A homepage deve listar os jogos. O `Upgrade` é obrigatório: o celular usa `/ws/player` e a tela compartilhada usa `/ws/screen`.

O `ufw` pode ficar inativo. Nesse caso o Ubuntu não filtra portas. HTTPS ainda exige que 80 e 443 cheguem no droplet, pelo firewall da DigitalOcean se ele estiver ligado.

### 5. Cloudflare e certificado HTTPS no droplet

O domínio de teste fica na Cloudflare e aponta para o IPv4 do droplet. Exemplo: `inkgames.dev.app.gvitor.dev`.

Na Cloudflare, crie ou edite o registro:

| Campo | Valor |
| --- | --- |
| Type | `A` |
| Name | `inkgames.dev.app` |
| IPv4 address | IPv4 do droplet |
| Proxy status | **DNS only** (nuvem cinza) |

Deixe a nuvem cinza. Com a nuvem laranja, o tráfego passa pela Cloudflare. O certificado Universal da zona cobre só o domínio raiz e um nível de subdomínio, como `gvitor.dev` e `*.gvitor.dev`. Um nome com vários níveis, como `inkgames.dev.app.gvitor.dev`, fica de fora. O HTTP até redireciona, mas o HTTPS falha com `TLS handshake failure` e o `openssl` não recebe certificado.

Confira o DNS. Com a nuvem cinza, o resultado precisa ser o IPv4 do droplet, não um IP da Cloudflare:

```bash
getent hosts inkgames.dev.app.gvitor.dev
```

No droplet, coloque o domínio no Nginx:

```bash
tee /etc/nginx/sites-available/inkgames >/dev/null <<'EOF'
server {
    listen 80 default_server;
    server_name inkgames.dev.app.gvitor.dev;

    location / {
        proxy_pass http://127.0.0.1:3000;
        proxy_http_version 1.1;
        proxy_set_header Host $host;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
        proxy_set_header X-Forwarded-Proto $scheme;
        proxy_set_header Upgrade $http_upgrade;
        proxy_set_header Connection "upgrade";
        proxy_read_timeout 3600s;
    }
}
EOF

nginx -t
systemctl reload nginx
curl -fsS -H "Host: inkgames.dev.app.gvitor.dev" http://127.0.0.1/healthz
```

Abra `http://inkgames.dev.app.gvitor.dev`. A homepage precisa carregar em HTTP antes do Certbot. As portas 80 e 443 precisam estar alcançáveis.

Emita o certificado e o redirect de HTTP para HTTPS:

```bash
certbot --nginx -d inkgames.dev.app.gvitor.dev --redirect
```

O Certbot pede e-mail, aceita os termos e altera o Nginx. A renovação fica automática.

Confira no droplet:

```bash
systemctl is-active inkgames nginx
curl -fsS http://127.0.0.1:3000/healthz
ss -lntp | grep -E ':80|:443|:3000'
nginx -t
certbot certificates
curl -fsS https://inkgames.dev.app.gvitor.dev/healthz
certbot renew --dry-run
```

Confira de fora:

```bash
curl -fsSI http://inkgames.dev.app.gvitor.dev/healthz
curl -fsS https://inkgames.dev.app.gvitor.dev/healthz
echo | openssl s_client -connect inkgames.dev.app.gvitor.dev:443 -servername inkgames.dev.app.gvitor.dev 2>/dev/null | openssl x509 -noout -subject -issuer -dates
```

O `healthz` em HTTPS precisa responder `ok`. No navegador, `https://inkgames.dev.app.gvitor.dev` precisa abrir com cadeado. Com a página em HTTPS, o WebSocket usa `wss`.

Para manter a nuvem laranja nesse nome de vários níveis, a Cloudflare precisa de Total TLS ou de um Advanced Certificate que cubra o hostname, e o SSL/TLS fica em **Full (strict)**. No teste atual, nuvem cinza e Certbot no droplet bastam.

### 6. Cadastrar perguntas de Sócios de merda

Resenha sobe com o catálogo de demonstração. Sócios de merda só começa a partida padrão com pelo menos 10 perguntas no SQLite. Troque o token e os textos:

```bash
curl -fsS -X POST http://127.0.0.1:3000/internal/amigos-de-merda/perguntas \
  -H "content-type: application/json" \
  -H "x-api-token: SEU_TOKEN" \
  -d '{"questions":["Pergunta 1?","Pergunta 2?","Pergunta 3?","Pergunta 4?","Pergunta 5?","Pergunta 6?","Pergunta 7?","Pergunta 8?","Pergunta 9?","Pergunta 10?"]}'

curl -fsS http://127.0.0.1:3000/internal/amigos-de-merda/perguntas \
  -H "x-api-token: SEU_TOKEN"
```

A API interna exige o header `x-api-token` igual a `X_API_TOKEN`. Sem esse token configurado, a API recusa o acesso.

### 7. Atualizar para outra tag

Baixe o pacote novo, substitua o binário e o site, e preserve `data/`:

```bash
TAG=dev-2026-12-30

cd /tmp
curl -L -o inkgames-release.tar.gz \
  "https://github.com/gvitorguimaraes/ink-games/releases/download/${TAG}/inkgames-release.tar.gz"

systemctl stop inkgames
tar -xzf inkgames-release.tar.gz -C /opt/inkgames --strip-components=1
chmod +x /opt/inkgames/party-app
chown -R ink:ink /opt/inkgames
systemctl start inkgames
curl -fsS http://127.0.0.1:3000/healthz
```

### Se o serviço sair com 217/USER

```bash
systemctl stop inkgames
id ink || useradd --system --user-group --home-dir /opt/inkgames --shell /usr/sbin/nologin ink
id ink
chown -R ink:ink /opt/inkgames
chmod +x /opt/inkgames/party-app
systemctl daemon-reload
systemctl reset-failed inkgames
systemctl start inkgames
systemctl status inkgames --no-pager
curl -fsS http://127.0.0.1:3000/healthz
```
