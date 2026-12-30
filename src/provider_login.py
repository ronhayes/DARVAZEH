"""One-shot login. Input and output use private pipes, never argv or logs."""
import base64
import hashlib
import http.client
import ipaddress
import json
import os
from pathlib import Path
import secrets
import ssl
import sys
import tempfile
import time
import urllib.request


def verified(path, digest):
    data = path.read_bytes()
    if hashlib.sha256(data).hexdigest() != digest:
        raise SystemExit(11)
    return data


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *args, **kwargs):
        return None


def proton(root, request):
    # Import only the authenticated xProton manual-login modules, never the
    # account generator, mutable site packages, or cached Python bytecode.
    files = {
        "__init__": "6c25fa9d951deaee2467e778e43602621e0e6383e03e0a9f30da325f7703f2f0",
        "api": "e76a4cb8125e935ef4da285e32deb3dd3bcb0f54123c19cedab226650d527382",
        "consts": "cc78a25944a2f52f63328c68c7867f0e20595dc7581461f7143a875f7458b7a4",
        "util": "c7a86adf6c1be7e2f54ec8f14f9e873e23472c71bad32359daf2252ab7bd946c",
        "ed25519": "88235633a00d1955549a1811141ff70b17e91bab69dea847e868cc4483fe3473",
        "srp": "adf472751abdcf5c61658be71a87b8a3a063a393f7052e7672e17c687d62a12f",
    }
    with tempfile.TemporaryDirectory() as work:
        pkg = Path(work, "xpl")
        pkg.mkdir()
        for module, digest in files.items():
            name = module + ".py"
            (pkg / name).write_bytes(verified(root / "xpl" / name, digest))
        sys.path.insert(0, work)
        os.environ["XPROTON_ETC_DIR"] = work
        from xpl import api, ed25519, srp

        if request.get("check"):
            return True
        urllib.request.install_opener(urllib.request.build_opener(NoRedirect()))
        # Proton SessionHolder uses the API core version, not the GTK package version.
        client = api.ProtonClient(config={"app_version": "linux-vpn-gui@5.2.5"})
        otp = request.get("otp")
        if otp:
            # Use a single code supplied by the user, never a TOTP seed.
            api.totp_now = lambda *_: otp
        try:
            if "session" in request:
                session = api.Session.from_dict(request["session"])
                if request.get("authenticate") and (session.expires_at or 0) <= time.time() + 120:
                    session = client.refresh(session)
            else:
                session = client.login(request["user"], request["password"], otp or None)
        except api.ApiError as error:
            if "session" in request:
                raise SystemExit(22)
            raise SystemExit({5003: 15, 9001: 16, 8001: 17, 8002: 18,
                              10013: 19, 429: 20}.get(error.code, 21))
        except api.XProtonError as error:
            raise SystemExit(18 if "2FA" in str(error) else 14)
        if request.get("authenticate"):
            if not session.uid or not session.access_token or not session.refresh_token:
                raise SystemExit(22)
            return json.dumps(session.to_dict())
        try:
            servers = client.get_free_servers(session)
        except api.ApiError as error:
            raise SystemExit(22 if error.code in (401, 10013) else 14)
        choices = [s for s in servers
                   if s["exit_country"] == request["code"] and s["entry_ip"] and s["public_key"]]
        if not choices:
            raise SystemExit(13)
        server = min(choices, key=lambda s: (s.get("score") or 10**9, s["load"]))
        seed = secrets.token_bytes(32)
        pem = ed25519.spki_pem(ed25519.ed25519_public_key(seed))
        if not client.get_certificate(session, pem, "darvazeh-" + request["code"])["certificate"]:
            raise SystemExit(14)
        return config(ed25519.wireguard_private_key(seed), server["public_key"],
                      server["entry_ip"], 51820, "10.2.0.2/32", "10.2.0.1")


def config(private, public, endpoint, port, address, dns, psk=None):
    ip = ipaddress.IPv4Address(endpoint)
    if not ip.is_global or not 1 <= port <= 65535:
        raise ValueError()
    for key in [private, public] + ([psk] if psk else []):
        if len(base64.b64decode(key, validate=True)) != 32:
            raise ValueError()
    shared = f"PresharedKey = {psk}\n" if psk else ""
    return (f"[Interface]\nPrivateKey = {private}\nAddress = {ipaddress.IPv4Interface(address)}\n"
            f"DNS = {ipaddress.IPv4Address(dns)}\n[Peer]\nPublicKey = {public}\n{shared}"
            f"Endpoint = {ip}:{port}\nAllowedIPs = 0.0.0.0/0\nPersistentKeepalive = 25\n")


def hide(root, request):
    locations = verified(root / "modules/locations.sh",
                         "82ec861c0774fb972bee386dd3d7dfd88738f560fb6c781b06475c8fa0fa4ad8")
    ca = verified(root / "CA.pem", "ac48597e72486e4dbcc06e7439e64d96d1997dfd7ea3ed054ef2697ab69af977")
    context = ssl.SSLContext(ssl.PROTOCOL_TLS_CLIENT)
    context.load_verify_locations(cadata=ca.decode("ascii"))
    if request.get("check"):
        return True
    row = next(line.split("|") for line in locations.decode().splitlines()
               if line.split("|")[0].isdigit() and line.split("|")[1] == request["code"])
    host = row[4].split(".")[0]

    def post(server, operation, **payload):
        connection = http.client.HTTPSConnection(server + ".hideservers.net", 432,
                                                  timeout=15, context=context)
        try:
            connection.connect()
            remote = connection.sock.getpeername()[0]
            data = json.dumps(dict(payload, host=server, domain="hide.me"))
            connection.request("POST", "/v1.0.0/" + operation, data, {"Content-Type": "application/json"})
            response = connection.getresponse()
            if not 200 <= response.status < 300:
                if response.status == 401 and operation == "connect":
                    raise SystemExit(22)
                raise SystemExit(12 if operation == "accessToken" else 14)
            return remote, json.loads(response.read(65536))
        finally:
            connection.close()

    token = request.get("session")
    if token is None:
        _, token = post("free-nl" if row[3] == "free" else "nl", "accessToken",
                        username=request["user"], password=request["password"])
    if not isinstance(token, str) or not token:
        raise SystemExit(12)
    if request.get("authenticate"):
        return json.dumps(token)
    remote, data = post(host, "connect", accessToken=token, publicKey=request["public"])
    address = next(a for a in data["allowedIps"] if ":" not in a)
    dns = next(a for a in data["DNS"] if ":" not in a)
    return config(request["private"], data["publicKey"], remote, data["endpoint"]["Port"],
                  address, dns, data.get("presharedKey"))


if __name__ == "__main__":
    try:
        args = json.load(sys.stdin)
        login = {"xproton": proton, "hideroute": hide}[args["kind"]]
        print(login(Path(args["root"]), args))
    except Exception:
        raise SystemExit(14)
