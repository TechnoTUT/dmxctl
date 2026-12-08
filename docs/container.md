# コンテナでの実行

`dmxctl serve` を、コンテナと Kubernetes で動作させる手順です。イメージは Podman でも Docker でも作成できます。画面は利用せず、自動操作・Art-Net の出力・操作パネルのみを動作させます。

## 対応する機能

### 利用できる機能

- Art-Net による照明機材への値の送信
- ブラウザの操作パネル。Service では TCP の 80 番で受信する
- OSC の受信。UDP の 9000 番で受信する
- `ctl` コマンドによる様子の確認・操作

### 利用できない機能・注意点

- NDI\
  NDI のライブラリは配布条件のため、イメージに含めていません。利用者が公式サイトから取得すると利用できます。手順は [NDI の利用](#ndi-の利用) にあります
- USB-DMX\
  このイメージは Art-Net の出力のみを想定しており、USB-DMX は利用しません
- MIDI と音声の入力\
  入力は OSC と操作パネルのみです
- Ableton Link と PRO DJ LINK\
  これらは同一の L2 ネットワークが必要なため、Pod の標準ネットワークでは届きません。照明の VLAN lbar へ直接出力する設定は、Infra 側で VLAN 30 のブリッジを作成してから行います

## ファイル

| ファイル | 役割 |
|---|---|
| `Containerfile` | ビルドと実行のイメージ。画面の無い `dmxctl-server` をビルドし、イメージの中には `dmxctl` の名前で配置する。実行するのは `dmxctl serve` のみ |
| `deploy/container/fetch-ndi.sh` | イメージの中の `dmxctl-fetch-ndi`。NDI の公式サイトからライブラリを取得し、`/data/ndi` に配置する |
| `deploy/kubernetes/components/ndi/` | NDI を利用するときの追加分。起動前にライブラリを取得する initContainer を追加する |
| `.dockerignore` | ビルドに送信しないもの。`target/` などは数 GB あるため除外する |
| `deploy/kubernetes/` | Kubernetes のマニフェスト。`kubectl apply -k` で配置できる |
| `deploy/kubernetes/argocd-application.example.yaml` | Infra の Argo CD に登録する Application の例 |

## NDI の利用

NDI のライブラリ `libndi.so.6` は、配布条件のためイメージに含めていません。代わりに、利用者がイメージ内の `dmxctl-fetch-ndi` で NDI の公式サイトから取得し、`/data/ndi` に配置します。dmxctl は起動時にそこを探索します。ライブラリが無くても起動はでき、NDI のみが利用できません。

取得すると、NDI SDK の使用許諾に同意したことになります。同意する主体は、このスクリプトを実行する利用者です。許諾には、コンテナやクラウドでの利用に関する条件が含まれています。自身の利用が条件に適合するかを、事前に確認します。同意しない限りスクリプトは何も取得せず、`--accept-license` か `NDI_ACCEPT_LICENSE=yes` を付与したときのみ取得します。

取得するのは、動作中の CPU に適合するライブラリと使用許諾の文書のみです。arm64 では Raspberry Pi 4 向けのビルドを選択しますが、arm64 のイメージで読み込めるかは未確認です。ダウンロード元は環境変数 `NDI_SDK_URL` で変更でき、ハッシュの照合は行いません。信頼できる取得元のみを指定します。取得先が `/data` の下にあるため、PVC やボリュームに残り、次回以降の起動では取得を省略します。

### Podman と Docker

`/data` を保存するボリュームに対して、一度のみ取得します。

```
podman run --rm -v "$PWD/data:/data:Z" --entrypoint dmxctl-fetch-ndi dmxctl:0.1.0 --accept-license
```

以降の起動では、次の2点が必要です。

- `--inputs configured` の付与\
  `serve` は既定で入力をすべて無効にするため、付与しないと NDI の受信が始まりません
- `ndi.enabled` の有効化\
  `project.json` で `ndi.enabled` を `true` にします

```
podman run … dmxctl:0.1.0 serve --project /data/project.json --listen 127.0.0.1:9190 --inputs configured
```

### Kubernetes

使用許諾に同意するときのみ、`deploy/kubernetes/components/ndi/kustomization.yaml` の `NDI_ACCEPT_LICENSE` を `"yes"` に変更します。次に、`deploy/kubernetes/kustomization.yaml` へ追加して適用します。

```yaml
components:
  - components/ndi
```

`NDI_ACCEPT_LICENSE` を `"no"` のまま追加すると、initContainer が失敗して Pod が `Init:CrashLoopBackOff` になり、dmxctl 本体も起動しません。同意しない場合は追加しません。`deployment.yaml` は `--inputs configured` を付与しているため、Kubernetes では `project.json` の `ndi.enabled` を有効にするのみで十分です。

Pod の起動のたびに initContainer が動作しますが、PVC にライブラリがあれば、何もせずに終了します。初回のみ、Pod からインターネットへの接続が必要です。インターネットへ接続できない環境では、ライブラリを手動で `/data/ndi/libndi.so.6` に配置します。

### 動作の確認とソースの指定

起動後に `kubectl -n dmxctl logs deploy/dmxctl` で、NDI のライブラリが見つからないというログが無いことを確認します。

コンテナには Avahi のデーモンが無く、Pod のネットワークではマルチキャストも届かないため、NDI のソースは自動では検出されません。送信側の IP アドレスを、NDI の設定ファイル `/data/.ndi/ndi-config.v1.json` に記述して指定します。

```json
{ "ndi": { "networks": { "ips": "192.168.11.20" } } }
```

この設定ファイルの指定は NDI のライブラリの仕様によるもので、dmxctl のコンテナではまだ実機で確認していません。

## イメージの作成

ビルドにはサブモジュール `moip-engine/` が必要です。事前に取得してから作成します。

```
git submodule update --init --recursive
podman build -t dmxctl:0.1.0 -f Containerfile .
```

Docker の場合も、`docker build -t dmxctl:0.1.0 -f Containerfile .` で同様に作成できます。初回は Rust のビルドに数十分かかる場合があります。2回目以降はキャッシュにより高速化されます。

## 手元での試行

本番の設定には触れず、コピーした設定で試します。

```
mkdir -p data && cp examples/cli/project.json data/
podman run --rm --name dmxctl -p 8080:8080 -v "$PWD/data:/data:Z" dmxctl:0.1.0
```

別の端末から様子を確認します。

```
podman exec dmxctl dmxctl ctl status
```

イメージの既定は、実機に出力せず、自動保存もしない安全な設定です。実機へ出力する手順は後述の [実機への出力](#実機への出力) にあります。

## Kubernetes への配置

前提は [Infra](https://github.com/TechnoTUT/Infra) の構成です。設定の保存に `nfs-client`、イメージの配置先に `registry.svc.technotut.net`、固定 IP に LoadBalancer の範囲と `lbipam.technotut.net/static` のラベルを利用します。

### 1. イメージの配置

```
podman tag dmxctl:0.1.0 registry.svc.technotut.net/dmxctl:0.1.0
podman push registry.svc.technotut.net/dmxctl:0.1.0
```

### 2. マニフェストの適用

namespace を作成し、一式を適用します。

```
kubectl create namespace dmxctl
kubectl apply -k deploy/kubernetes
```

Argo CD で管理するときは、`deploy/kubernetes/` を Infra の `k8s/manifest/dmxctl/` にコピーし、`argocd-application.example.yaml` を `k8s/manifest/apps/dmxctl.yaml` として配置します。

### 3. 設定の投入

設定の `project.json` は Secret の `dmxctl-seed` に格納します。Pod の起動時に、PVC の `/data` に設定が無いときのみ、initContainer が Secret からコピーします。PVC に既に設定があれば何もしないため、GUI で変更した内容は消えません。

Secret は手元の設定から作成します。設定には合言葉などが含まれるため、Git には含めません。形式の見本は `deploy/kubernetes/example/project.json` にあり、Kustomize で ConfigMap の `dmxctl-example` になります。

```
kubectl -n dmxctl create secret generic dmxctl-seed --from-file=project.json=$HOME/.config/dmxctl/project.json
```

Secret を作成した後で Pod を起動します。`kubectl -n dmxctl rollout restart deploy/dmxctl` で、すぐに再起動できます。

- Secret の作成は初回のみで十分です。Secret を再作成しても、PVC に設定があれば置換されません
- 設定を再投入したいときは、PVC の `project.json` を削除してから Pod を再起動します。**削除する前に、必ずバックアップを取得します**

### 4. 様子の確認

```
kubectl -n dmxctl logs deploy/dmxctl
kubectl -n dmxctl exec deploy/dmxctl -- dmxctl ctl status
```

ログに `"ready":true` が出力されれば、起動は完了しています。

## 実機への出力

マニフェストの `args` の既定は `--output none` です。Art-Net を実機へ送信するときは、設定の出力先、つまり `project.json` の `outputs` を確認してから、次のように変更して適用します。

```yaml
        - --output
        - live
```

`--output live` にすると、設定の出力先へ Art-Net を送信します。最初は `none` のまま、`ctl` で最終の DMX 値を確認することを推奨します。

## 別の PC からの操作

`dmxctl connect` のクライアントから操作するときは、listen を追加します。listen には認証がなく、接続した人は設定の読み込み・保存やレーザーの ARM まで実行できます。そのため、既定では開放していません。照明用の LAN の中でのみ利用します。

`deployment.yaml` の `args` に次の内容を、`ports` に `containerPort: 9300` を、`service.yaml` の `ports` に 9300 を追加します。

```yaml
        - --remote-listen
        - 0.0.0.0:9300
```

`--remote-allow-safety-edit` を追加すると、クライアントから安全の設定も変更できます。対象は、機材定義の安全な値と ARM の要否、レーザーなどの動いてよい範囲、保護された機材のパッチ、ムービングの向きの校正、ARM とレーザーの合図の割り当てです。安全の設定を変更するときのみ一時的に追加し、終了後は削除します。

## 安全のための規約

- ARM の解除\
  ARM は起動のたびに解除されます。保存もされず、CLI からは ARM にできません
- 停止時の安全な値\
  停止するときは安全な値を送信してから停止します。Kubernetes は SIGTERM を送信します。`terminationGracePeriodSeconds` を10秒にしているのは、この安全な値を送信する時間を確保するためです
- Pod の数\
  Pod は1つのみ動作させます。2つ動作させると、同一の Art-Net の値が交互に届きます
- 操作パネルの PIN\
  操作パネルを有効にするときは PIN を設定します。操作パネルは LAN に公開されます。`project.json` の `web_pin` が空のままだと、LAN の誰でも操作できます
- 制御用のポート\
  制御用のポートはコンテナの内部にのみ公開します。外部からは届きません。`ctl` は `kubectl exec` で利用します

## ポート

| 番号 | 種類 | 用途 |
|---|---|---|
| Service の 80 → Pod の 8080 | TCP | 操作パネル。番号は `project.json` の `web_port` |
| 9000 | UDP | OSC の受信。番号は `project.json` の `osc_port` |
| 9190 | TCP | 制御用。コンテナの内部のみ。`ctl` の既定の接続先 |
| 9300 | TCP | `dmxctl connect` のクライアントからの接続の待ち受け。既定では開放しない。開放する方法は [別の PC からの操作](#別の-pc-からの操作) |
| 6454 | UDP | Art-Net の送信先。照明機材や Art-Net ノードへ出力する |
| 5568 | UDP | sACN (E1.31) の送信先。マルチキャストは Pod のネットワークでは届かない場合が多いため、受け手の IP アドレスを指定する |

## 更新

新しいバージョンを公開するときは、イメージを新しいタグで作成して配置し、`deploy/kubernetes/deployment.yaml` の `image:` を変更します。Argo CD の場合は、Infra に変更を反映します。Recreate で入れ替わるため、入れ替えの間は一時的に出力が停止します。

## 未対応の項目

- 現在の Kubernetes のマニフェストは Infra のレジストリのイメージを参照しています。GHCR に配置したイメージを利用するには、`deployment.yaml` の `image:` を `ghcr.io/technotut/dmxctl` に変更します
- プルリクエストではイメージを作成して `dmxctl help` が動作するかのみを確認し、イメージは送信しません
- `main` へ push すると、`ghcr.io/technotut/dmxctl:main` と、`sha-` の後に commit の短い番号を付けたタグで、GHCR に送信します
- タグ `v*` を push すると、`0.2.0` のようなタグで GHCR に送信します
- 照明の VLAN lbar へ直接出力する設定は未作成です。必要なときは Infra で VLAN 30 のブリッジと NAD を作成してから、`deployment.yaml` のコメントアウトを解除します
- 実機の照明への出力はまだ確認していません。Infra の qlcplus も通常の Pod のネットワークで Art-Net を送信しているため、同一の方法で届く見込みです
