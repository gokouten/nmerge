# nmerge

[English](../../README.md) · [简体中文](README.zh-CN.md) · [繁體中文](README.zh-TW.md) · [日本語](README.ja.md) · **한국어** · [Deutsch](README.de.md) · [Français](README.fr.md) · [Español](README.es.md)

WinMerge를 본보기로 만든 Windows, macOS, Linux용 파일·폴더 비교 도구입니다.
화면은 [NSH](https://github.com/longbridge/nsh)로 만들었고 비교 엔진은 별도의 Rust 라이브러리입니다.

> 푸시할 때마다 GitHub의 Windows와 macOS에서 빌드, 테스트, 실행을 확인합니다. 아직 새 프로그램이라 오래 써 본 사례가 없으니 중요한 파일은 백업해 두세요.

## 할 수 있는 일

- **텍스트**: 창 2개 또는 3개, 줄 단위와 줄 안의 차이, 편집, 차이 복사, 실행 취소, 찾기와 바꾸기, 책갈피, 이동한 줄, 구문 색, 패치와 HTML 보고서.
- **3방향 병합**: 자동 병합, 충돌 파일, 충돌마다 쓸 쪽을 고르는 결과 창.
- **폴더**: 폴더 2개 또는 3개, 비교 방법 7가지, 필터, 열 30개, 복사·이동·삭제·이름 바꾸기, 이름이 바뀐 파일 찾기, 압축 파일(zip, tar, 7z)을 폴더처럼 열기.
- **표**: CSV와 TSV를 열로 보여 주고 무시할 열을 고를 수 있습니다.
- **이미지**: 다른 부분 표시, 겹쳐 보기, 와이프, 확대·축소, 회전, 애니메이션, SVG, 그림에서 인식한 글자 비교.
- **바이너리**: 16진수와 문자 보기, 편집, 템플릿, 인코딩과 디코딩.
- **웹 페이지**: 페이지를 나란히 두고 함께 움직이며 글자, 스크린샷, 소스, 사용한 파일로 비교.
- **플러그인**: 풀기, 비교 전 처리, 정렬, 편집 스크립트. 직접 만든 명령도 쓸 수 있습니다.

## 설치

macOS 또는 Linux에서 [Homebrew](https://brew.sh) 사용:

```sh
brew tap gokouten/nmerge https://github.com/gokouten/nmerge
brew install --cask gokouten/nmerge/nmerge
```

Windows에서 [Chocolatey](https://chocolatey.org) 사용(관리자 터미널에서 실행):

```powershell
choco source add -n=nmerge -s="https://raw.githubusercontent.com/gokouten/nmerge/main/choco/feed/index.json"
choco install nmerge
```

Ubuntu 24.04, Debian 13 이상에서 .deb 패키지 사용:

```sh
curl -LO https://github.com/gokouten/nmerge/releases/latest/download/nmerge-Linux-amd64.deb
sudo apt install ./nmerge-Linux-amd64.deb
```

이렇게 설치하면 터미널에서 `nmerge` 명령도 쓸 수 있습니다. [Releases](https://github.com/gokouten/nmerge/releases)에서 내려받아도 됩니다.

- **Windows**: 압축을 풀고 `nmerge.exe`를 실행합니다. 따로 설치할 것은 없습니다.
- **macOS**: 압축을 풀고 `nmerge.app`을 응용 프로그램으로 끌어다 놓습니다. Apple 실리콘과 Intel을 모두 지원합니다. 개발자 인증서로 서명하지 않아 처음에는 차단됩니다. 한 번 두 번 클릭한 뒤 시스템 설정 > 개인정보 보호 및 보안에서 아래로 내려 “그래도 열기”를 누르세요.
- **Linux**: GTK 4가 필요합니다. 웹 페이지 비교에는 WebKitGTK 6.0도 필요합니다.

### 소스에서 빌드

Rust가 필요합니다. Linux에서는 GTK 4 개발 패키지도 필요합니다(Ubuntu: `libgtk-4-dev clang`).

```sh
cargo run --release -- left.txt right.txt
cargo run --release -- left.txt middle.txt right.txt
cargo run --release -- left-folder right-folder
cargo test --workspace
```

## 화면 언어

시스템 언어를 따릅니다. 옵션 > 일반에서 바꿀 수 있습니다.
(0.16부터. 그 전 버전은 중국어만 있습니다.)

## macOS 단축키

Windows와 같이 Ctrl을 씁니다. 실행 취소, 잘라내기, 복사, 붙여넣기, 모두 선택은 ⌘로도 됩니다.
옵션 > 단축키에서 Ctrl을 ⌘로 바꾸고, 시스템과 겹치는 키를 보고, 하나씩 고치고, iCloud Drive에 저장해 다른 Mac에서 쓸 수 있습니다.

## 명령줄

WinMerge와 같은 방식이며 `-` 또는 `/`로 시작합니다. 자주 쓰는 것:

| 옵션 | 뜻 |
| --- | --- |
| `-r`, `-f "*.c;*.h"`, `-m Quick` | 하위 폴더 포함, 필터, 비교 방법(Full, Quick, Binary, Date, SizeDate, Size, Existence) |
| `-t Text` | Text, Table, Binary, Image, Webpage 중 무엇으로 비교할지 |
| `-wl`, `-wm`, `-wr` | 이쪽을 읽기 전용으로 |
| `-dl`, `-dm`, `-dr` | 경로 대신 보여 줄 설명 |
| `-l`, `-c`, `-fl`, `-fm`, `-fr` | 커서가 시작할 줄, 열, 창 |
| `-ignorews:2`, `-ignorecase`, `-ignoreeol`, … | 무시할 것(설정으로 남습니다) |
| `-e`, `-x`, `-xq` | Esc 한 번에 종료, 같으면 종료(알림 있음, 없음) |
| `-s`, `-sw`, `-s-` | 열려 있는 창을 사용(같은 방식으로 시작한 창), 닫힐 때까지 기다림, 항상 새로 열기 |
| `-al`, `-am`, `-ar` | 파일 3개를 비교한 뒤 왼쪽, 가운데, 오른쪽으로 자동 병합 |
| `-or`, `-o` | 보고서 쓰기, 병합 결과를 저장할 곳 |
| `-noninteractive -enableexitcode` | 창을 열지 않음, 종료 코드 0은 같음, 1은 다름, 2는 오류 |
| `-unpacker`, `-prediffer` | 사용할 플러그인 |
| `-noprefs`, `-cfg name=value`, `-inifile file` | 저장된 설정을 쓰지 않음, 하나만 바꾸기, 이 파일에 설정 저장 |

## 아직 안 되는 것

- 여러 쪽짜리 그림을 원래 형식으로 저장할 수 없습니다. EMF와 WMF는 지원하지 않습니다.
- 바이너리 비교에서 디스크를 직접 열 수 없습니다.
- WinMerge 플러그인(`.sct`, `.dll`)은 쓸 수 없습니다.
- 회색 메뉴 항목은 아직 없는 WinMerge 기능입니다.

모든 기능, 필터 문법, 소스 구성은 [자세한 설명](../details.zh-CN.md)(중국어)에 있습니다.

## 라이선스

WinMerge(GPL)의 코드, 아이콘, 번역을 복사하지 않았습니다. 아이콘과 글은 모두 직접 만든 것입니다.
아직 라이선스 파일이 없으므로 모든 권리를 보유합니다. 나중에 추가할 수 있습니다.
