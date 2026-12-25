#!/usr/bin/env python3
"""anaya-credproxy: the credential-injecting proxy for engineer lanes.

A lane never holds a Claude credential: its CLI runs with ANTHROPIC_BASE_URL=http://<env gateway>:3130 and a
per-session key as its "credential". This proxy swaps that key for the real credential of the key's route and
forwards to the Anthropic API, streaming the response back.

State (re-read on every request, so there is no reload), default /run/anaya-cred (a tmpfs), env CREDPROXY_DIR:
  cred/api, cred/subscription   the real API key / OAuth token (0600)
  keys/<session key>            {"route": "api|subscription", "ip": "10.89.x.y", "expires": <unix>, "session": "<id>"}

Only POST /v1/messages and POST /v1/messages/count_tokens (query string allowed) pass, with a known, unexpired
key called from its bound IP. One stdout line per request; never a credential or a full key.

Only clients in CREDPROXY_ALLOW (default 10.89.0.0/16,127.0.0.1/32: the container networks and the host) are served;
any other source is closed before a byte is parsed.

Env: CREDPROXY_UPSTREAM (https://api.anthropic.com), CREDPROXY_LISTEN (0.0.0.0:3130), CREDPROXY_DIR, CREDPROXY_ALLOW.
Python 3 standard library only. Installed by `cargo run -- missions:engineer-kit`.
"""
import http.client
import http.server
import ipaddress
import json
import math
import os
import re
import socketserver
import sys
import time
import urllib.parse

UPSTREAM = urllib.parse.urlsplit(os.environ.get('CREDPROXY_UPSTREAM') or 'https://api.anthropic.com')
LISTEN = os.environ.get('CREDPROXY_LISTEN') or '0.0.0.0:3130'
STATE = os.environ.get('CREDPROXY_DIR') or '/run/anaya-cred'
ALLOW = [ipaddress.ip_network(n.strip()) for n in
         (os.environ.get('CREDPROXY_ALLOW') or '10.89.0.0/16,127.0.0.1/32').split(',') if n.strip()]

ROUTES = ('api', 'subscription')
PATHS = ('/v1/messages', '/v1/messages/count_tokens')
KEY_RE = re.compile(r'^[0-9a-f]{64}$')
MAX_BODY = 64 * 1024 * 1024
UPSTREAM_TIMEOUT = 900
CLIENT_TIMEOUT = 120
# Hop-by-hop (RFC 9110 §7.6.1) plus the ones this proxy sets itself; the credential headers are handled apart.
HOP = {'connection', 'keep-alive', 'proxy-authenticate', 'proxy-authorization', 'proxy-connection', 'te',
       'trailer', 'trailers', 'transfer-encoding', 'upgrade', 'host', 'content-length'}
CRED_HEADERS = {'x-api-key', 'authorization'}


def log(ip, key, route, path, status, nbytes):
    prefix = key[:8] if key and KEY_RE.match(key) else '-'
    print('%s ip=%s key=%s route=%s path=%s status=%d bytes=%d' % (
        time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime()), ip, prefix, route or '-', path, status, nbytes), flush=True)


def allowed(ip):
    try:
        a = ipaddress.ip_address(ip)
    except ValueError:
        return False
    return any(a in n for n in ALLOW)


def read_file(path):
    try:
        with open(path, 'r') as f:
            return f.read()
    except OSError:
        return None


def lookup(key):
    """The key's binding, or None (unknown, unreadable, malformed). The key is validated before it names a file."""
    if not key or not KEY_RE.match(key):
        return None
    raw = read_file(os.path.join(STATE, 'keys', key))
    if raw is None:
        return None
    try:
        b = json.loads(raw)
    except ValueError:
        return None
    if not isinstance(b, dict) or b.get('route') not in ROUTES or not isinstance(b.get('ip'), str):
        return None
    exp = b.get('expires')
    if isinstance(exp, bool) or not isinstance(exp, (int, float)) or not math.isfinite(exp):
        return None
    return b


def credential(route):
    v = read_file(os.path.join(STATE, 'cred', route))
    v = (v or '').strip()
    if not v or '\r' in v or '\n' in v:
        return None
    return v


def presented_key(headers):
    k = (headers.get('x-api-key') or '').strip()
    if k:
        return k
    auth = (headers.get('authorization') or '').strip()
    if auth[:7].lower() == 'bearer ':
        return auth[7:].strip()
    return ''


class Handler(http.server.BaseHTTPRequestHandler):
    protocol_version = 'HTTP/1.1'
    server_version = 'anaya-credproxy'
    sys_version = ''
    timeout = CLIENT_TIMEOUT  # a silent or trickling client loses its socket

    def log_message(self, *a):
        pass  # one line per request, written by log() only

    def log_error(self, *a):
        pass

    def deny(self, status, error, key, route, path):
        body = json.dumps({'type': 'error', 'error': {'type': 'credproxy', 'message': error}}).encode()
        self.close_connection = True
        try:
            self.send_response(status)
            self.send_header('Content-Type', 'application/json')
            self.send_header('Content-Length', str(len(body)))
            self.send_header('Connection', 'close')
            self.end_headers()
            self.wfile.write(body)
            self.wfile.flush()
        except OSError:
            pass
        log(self.client_address[0], key, route, path, status, len(body))

    def handle_any(self):
        ip = self.client_address[0]
        raw_path = self.path or ''
        # Origin-form only: no absolute-form, no scheme-relative `//host/…` (urlsplit would read a netloc).
        parts = urllib.parse.urlsplit(raw_path) if raw_path.startswith('/') and not raw_path.startswith('//') else None
        path = parts.path if parts is not None and not parts.netloc else '-'
        key = presented_key(self.headers)

        if self.command != 'POST' or path not in PATHS:
            return self.deny(403, 'forbidden', key, None, path)
        # Forwarded target is rebuilt from the checked parts, never the raw request line.
        target = parts.path + ('?' + parts.query if parts.query else '')
        b = lookup(key)
        if b is None:
            return self.deny(403, 'unknown session key', key, None, path)
        if b['expires'] <= time.time():
            return self.deny(403, 'expired session key', key, None, path)
        if b['ip'] != ip:
            return self.deny(403, 'session key not valid from this address', key, None, path)
        route = b['route']
        cred = credential(route)
        if cred is None:
            return self.deny(503, 'credential unavailable', key, route, path)

        body = self.read_body()
        if body is None:
            return self.deny(413, 'request body too large or malformed', key, route, path)

        conn_tokens = {t.strip().lower() for v in (self.headers.get_all('connection') or []) for t in v.split(',')}
        out = {}
        for k, v in self.headers.items():
            lk = k.lower()
            if lk in HOP or lk in conn_tokens or lk in CRED_HEADERS:
                continue
            out[lk] = out[lk] + ', ' + v if lk in out else v  # repeated headers kept, joined
        if route == 'api':
            out['x-api-key'] = cred
        else:
            out['authorization'] = 'Bearer ' + cred
        out['content-length'] = str(len(body))

        try:
            if UPSTREAM.scheme == 'https':
                c = http.client.HTTPSConnection(UPSTREAM.hostname, UPSTREAM.port or 443, timeout=UPSTREAM_TIMEOUT)
            else:
                c = http.client.HTTPConnection(UPSTREAM.hostname, UPSTREAM.port or 80, timeout=UPSTREAM_TIMEOUT)
            c.request('POST', target, body=body, headers=out)
            r = c.getresponse()
        except (OSError, http.client.HTTPException):
            return self.deny(502, 'upstream unreachable', key, route, path)

        sent = 0
        try:
            self.send_response(r.status, r.reason)
            for k, v in r.getheaders():
                if k.lower() in HOP:
                    continue
                self.send_header(k, v)
            self.send_header('Transfer-Encoding', 'chunked')
            self.end_headers()
            while True:
                chunk = r.read1(65536)
                if not chunk:
                    break
                sent += len(chunk)
                self.wfile.write(b'%x\r\n%s\r\n' % (len(chunk), chunk))
                self.wfile.flush()
            self.wfile.write(b'0\r\n\r\n')
            self.wfile.flush()
        except (OSError, http.client.HTTPException):
            self.close_connection = True
        finally:
            c.close()
        log(ip, key, route, path, r.status, sent)

    def read_body(self):
        if 'chunked' in (self.headers.get('transfer-encoding') or '').lower():
            parts, total = [], 0
            while True:
                line = self.rfile.readline(1024)
                try:
                    n = int(line.split(b';')[0].strip(), 16)
                except ValueError:
                    return None
                if n < 0:
                    return None
                if n == 0:
                    while self.rfile.readline(1024) not in (b'\r\n', b'\n', b''):
                        pass
                    return b''.join(parts)
                total += n
                if total > MAX_BODY:
                    return None
                piece = self.rfile.read(n)
                if len(piece) != n or self.rfile.readline(1024) not in (b'\r\n', b'\n'):
                    return None  # short read / missing chunk terminator
                parts.append(piece)
        try:
            n = int(self.headers.get('content-length') or 0)
        except ValueError:
            return None
        if n < 0 or n > MAX_BODY:
            return None
        body = self.rfile.read(n) if n else b''
        return body if len(body) == n else None

    do_POST = do_GET = do_PUT = do_DELETE = do_PATCH = do_HEAD = do_OPTIONS = handle_any


class Server(socketserver.ThreadingMixIn, http.server.HTTPServer):
    daemon_threads = True
    allow_reuse_address = True

    def verify_request(self, request, client_address):
        # Runs before the request is read: an outside source is closed without parsing a byte.
        if allowed(client_address[0]):
            return True
        log(client_address[0], None, None, '-', 403, 0)
        return False


def main():
    host, _, port = LISTEN.rpartition(':')
    for d in ('cred', 'keys'):
        os.makedirs(os.path.join(STATE, d), mode=0o700, exist_ok=True)
    s = Server((host or '0.0.0.0', int(port)), Handler)
    print('credproxy listening %s:%d upstream=%s://%s' % (s.server_address[0], s.server_address[1],
                                                         UPSTREAM.scheme, UPSTREAM.netloc), flush=True)
    try:
        s.serve_forever()
    except KeyboardInterrupt:
        pass


if __name__ == '__main__':
    sys.exit(main())
