<p align="center"><img src="komsi/logo.png" alt="K-OMSI" width="420"></p>

# K-OMSI Lite

[K-OMSI](https://github.com/pcy200409/K-OMSI)의 가벼운 판입니다. 그래픽카드 메모리가 모자라거나 프레임이 낮은 컴퓨터를 위해, 무거운 기능을 빼고 기본 설정을 가볍게 했습니다. 보통 K-OMSI가 잘 돌아가면 이 판을 쓸 필요가 없습니다.

바탕은 K-OMSI 0.4.32.17이고 LAN 프로토콜은 18입니다. K-OMSI 0.4.32.10~0.4.32.17과 함께 탈 수 있습니다.

> **비공식 포크입니다.** 공식 [openOMSI](https://github.com/openOMSI-org/openOMSI)(openOMSI.org)와 관계없는 독립 프로젝트이며, openOMSI의 이름·로고는 원작자의 것입니다([TRADEMARKS.md](TRADEMARKS.md)). 문제는 공식 저장소가 아니라 [이 저장소의 이슈](https://github.com/pcy200409/K-OMSI-Lite/issues)로 알려 주세요.

**OMSI 2 정품이 설치되어 있어야 실행됩니다.** 이 프로그램에는 게임 콘텐츠가 들어 있지 않습니다.

## 설치

1. [Releases](https://github.com/pcy200409/K-OMSI-Lite/releases)에서 `openOMSI-<버전>-windows-x64.zip`을 받습니다.
2. K-OMSI와 **다른 새 폴더**에 풉니다. K-OMSI 폴더 옆이 좋습니다(예: `OMSI Addon Patch\K-OMSI-Lite`).
3. `openomsi-launcher-app.exe`를 실행합니다.

처음 켤 때 K-OMSI의 설정과 키 배치를 복사해 온 뒤 가볍게 바꿉니다. 이 작업은 한 번만 하므로, 그 뒤에 바꾼 설정은 그대로 남습니다. K-OMSI의 설정은 건드리지 않습니다.

- 설정 폴더: `C:\Users\<이름>\.openomsi-lite` (K-OMSI는 `.openomsi`)
- 맵·버스·플러그인: 컴퓨터에 있는 K-OMSI의 폴더를 같이 씁니다. 따로 쓰려면 설정 폴더의 `shared-content.txt`를 지우세요.
- 가벼운 설정으로 되돌리기: 설정 폴더의 `komsi-lite-preset` 파일을 지우고 다시 켜세요.

## K-OMSI와 다른 점

**뺀 것**

- 게임 안 OBIS 패널과 노선 받기, TACO 기록 플러그인 (OBIS 클라이언트는 따로 켜서 쓸 수 있습니다)
- C-ITS 경고 중 충돌·급커브·단속 카메라·구간 단속·권장 속도 (신호 잔여 시간은 남아 있습니다)
- 종이승차권(기사에게 건네는 표)과 모바일 승차권(휴대폰 QR) — 카드 태그와 매표는 그대로입니다
- 침수, 블랙아이스, 포트홀, 폭풍 정전, 지붕에 쌓이는 눈, 앞차 물보라
- 게임 안 오브젝트·스플라인 에디터, 맵 전체 불러오기

**그대로인 것**

- HTML 행선판·단말기, 단말기에서 정류장 넘기기, 앞뒤차 표시, 카드 태그 자세
- 한글 입력과 한글 정류장명

**가볍게 한 것**

- 처음 설정: Vanilla+ 화면, 시야 600 m, 작은 미러와 그림자, MSAA·SSAO·안개 끔, AI 차 60 %, AI 버스 10대, 사람 60명, 승객 절반, 시뮬레이션을 별도 스레드로
- 전용 메모리가 있는 그래픽카드에서는 텍스처를 늘 압축한 채로 둡니다.
- 메모리가 10초 넘게 모자라면 보이는 거리를 300 m까지 단계적으로 줄이고 화면에 알려 줍니다. 내 버스 텍스처는 줄이지 않습니다.

## 빌드와 라이선스

Windows는 `scripts\build-windows.cmd`로 빌드합니다. 자세한 내용은 [docs](docs)에 있습니다.

GNU AGPL v3 only ([LICENSE](LICENSE)). openOMSI와 K-OMSI를 바탕으로 했습니다.
