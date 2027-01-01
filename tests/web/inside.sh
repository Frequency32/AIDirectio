#!/bin/bash
# The part of test.sh inside the container: a home, a browser, and the checks.
mkdir -p /run/aidirectio /tmp/play /tmp/state /tmp/browser
python3 - <<'P'
import datetime
from cryptography import x509
from cryptography.hazmat.primitives import hashes, serialization as form
from cryptography.hazmat.primitives.asymmetric import ec

now = datetime.datetime.now(datetime.UTC)

def certificate(name, authority, signer=None):
    """Its key and itself. `signer` is another one's."""
    key = ec.generate_private_key(ec.SECP256R1())
    named = x509.Name([x509.NameAttribute(x509.NameOID.COMMON_NAME, name)])
    signing, signed_by = signer or (key, None)
    made = x509.CertificateBuilder().subject_name(named).issuer_name(signed_by.subject if signed_by else named).public_key(key.public_key())
    made = made.serial_number(x509.random_serial_number()).not_valid_before(now - datetime.timedelta(1)).not_valid_after(now + datetime.timedelta(9))
    made = made.add_extension(x509.BasicConstraints(authority, None), True)
    if not authority:
        made = made.add_extension(x509.SubjectAlternativeName([x509.DNSName(name)]), False)
    return key, made.sign(signing, hashes.SHA256())

trusted = certificate("Test", True)
key, cert = certificate("home.test", False, trusted)
open("/tmp/trusted.pem", "wb").write(trusted[1].public_bytes(form.Encoding.PEM))
open("/tmp/cert.pem", "wb").write(cert.public_bytes(form.Encoding.PEM))
open("/tmp/key.pem", "wb").write(key.private_bytes(form.Encoding.PEM, form.PrivateFormat.PKCS8, form.NoEncryption()))
P
cp /tmp/trusted.pem /etc/pki/ca-trust/source/anchors/; update-ca-trust
python3 /home.py & python3 /web/front.py &
export HOME=/tmp/browser
case $1 in
  chromium|languages)
    # A small picture first; the test puts the real code there before it opens the camera.
    python3 /web/film.py /tmp/film.y4m "nothing yet"
    /usr/lib64/chromium-browser/headless_shell --no-sandbox --disable-gpu --remote-debugging-port=9222 --remote-allow-origins='*' --ignore-certificate-errors \
      --use-fake-ui-for-media-stream --use-fake-device-for-media-stream --use-file-for-fake-video-capture=/tmp/film.y4m about:blank >/tmp/browser.log 2>&1 & ;;
  firefox)
    mkdir /tmp/profile
    firefox --headless --marionette --profile /tmp/profile about:blank >/tmp/browser.log 2>&1 & ;;
  webkit)
    export DISPLAY=:7 GDK_BACKEND=x11 GSK_RENDERER=cairo LIBGL_ALWAYS_SOFTWARE=1 WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS=1
    Xvfb :7 -screen 0 1280x900x24 >/dev/null 2>&1 &
    sleep 1; dbus-run-session -- WebKitWebDriver --port=4444 >/tmp/browser.log 2>&1 & ;;
esac
python3 /web/device.py "$1"; end=$?
[ $end = 0 ] || tail -5 /tmp/browser.log
exit $end
