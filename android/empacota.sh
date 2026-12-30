#!/bin/bash
# Gera o pacote da Play Store (loja/*.aab) e um APK igual a ele, para testar em emulador, assinados com a chave de envio.
#   TECLA_CERTA_SENHA=... BUNDLETOOL=.../bundletool.jar android/empacota.sh
# A senha só entra pelo ambiente. O APK não é para distribuir: quem assina o app para as pessoas é o Google, e quem
# instalasse este teria de desinstalar para receber o da loja.
set -euo pipefail
cd "$(dirname "$0")"
export TECLA_CERTA_SENHA="${TECLA_CERTA_SENHA:?falta a senha da chave de envio}"
chave=${TECLA_CERTA_CHAVE:-$HOME/.config/tecla-certa-android/tecla-certa.p12}
bt=$ANDROID_HOME/build-tools/36.0.0
versao=$(sed -n 's/.*versionName = "\(.*\)"/\1/p' app/build.gradle.kts)
numero=$(sed -n 's/.*versionCode = \(.*\)/\1/p' app/build.gradle.kts)
nome=../loja/tecla-certa_${versao}_${numero}

# Sem isto, a biblioteca pronta carregaria o caminho da pasta de quem compilou.
export RUSTFLAGS="--remap-path-prefix=$HOME=/x ${RUSTFLAGS:-}"
./gradlew bundleNouserlib assembleNouserlib

mkdir -p ../loja
cp app/build/outputs/bundle/nouserlib/app-nouserlib.aab "$nome.aab"
jarsigner -keystore "$chave" -storetype PKCS12 -storepass:env TECLA_CERTA_SENHA "$nome.aab" teclacerta > /dev/null
"$bt/zipalign" -f -P 16 4 "app/build/outputs/apk/nouserlib/TeclaCerta_$versao-nouserlib.apk" "$nome.apk"
"$bt/apksigner" sign --ks "$chave" --ks-key-alias teclacerta --ks-pass env:TECLA_CERTA_SENHA --v4-signing-enabled false "$nome.apk"
python3 -I confere_pacote.py "$nome.aab" "$nome.apk"
