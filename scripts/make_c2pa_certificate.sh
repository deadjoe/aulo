#!/bin/sh
# Make Aulo's Content Credentials (C2PA) signing certificate for release builds.
#
#   sh scripts/make_c2pa_certificate.sh
#
# It writes two files into a new folder and prints what to do with them: paste each
# into a GitHub Actions secret of the same name (repository Settings > Secrets and
# variables > Actions). The packaging workflows build them into release apps.
# The root's private key is deleted at the end: nothing else is ever signed with it.
# Run it again only to replace the certificate (old files keep their old signature).
set -eu

out="${1:-aulo-c2pa-certificate}"
mkdir -p "$out"
cd "$out"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

cat >"$work/root.cnf" <<'EOF'
[req]
distinguished_name = dn
[dn]
[v3]
basicConstraints = critical,CA:TRUE
keyUsage = critical,keyCertSign,cRLSign
subjectKeyIdentifier = hash
EOF
cat >"$work/signer.ext" <<'EOF'
basicConstraints = critical,CA:FALSE
keyUsage = critical,digitalSignature
# id-kp-documentSigning, the purpose C2PA signers carry.
extendedKeyUsage = 1.3.6.1.5.5.7.3.36
subjectKeyIdentifier = hash
authorityKeyIdentifier = keyid
EOF

openssl ecparam -name prime256v1 -genkey -noout -out "$work/root.key"
openssl req -new -x509 -key "$work/root.key" -sha256 -days 10950 \
  -subj "/CN=Aulo Content Credentials Root/O=Aulo" \
  -config "$work/root.cnf" -extensions v3 -out "$work/root.pem"
openssl ecparam -name prime256v1 -genkey -noout -out "$work/signer.key"
openssl req -new -key "$work/signer.key" -subj "/CN=Aulo/O=Aulo" -out "$work/signer.csr"
openssl x509 -req -in "$work/signer.csr" -CA "$work/root.pem" -CAkey "$work/root.key" \
  -CAcreateserial -days 9125 -sha256 -extfile "$work/signer.ext" -out "$work/signer.pem"

cat "$work/signer.pem" "$work/root.pem" >AULO_C2PA_CERT_PEM.txt
openssl pkcs8 -topk8 -nocrypt -in "$work/signer.key" -out AULO_C2PA_KEY_PEM.txt
chmod 600 AULO_C2PA_KEY_PEM.txt

echo
echo "Made $(pwd)/AULO_C2PA_CERT_PEM.txt and AULO_C2PA_KEY_PEM.txt."
echo "Paste each file's whole contents into the GitHub Actions secret of the same name,"
echo "then delete this folder."
