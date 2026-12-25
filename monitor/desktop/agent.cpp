// Native window for the TypeScript workspace. Only the loopback service supplies content.
#include <WebView2.h>
#include <functional>
#include <string>
#include <type_traits>
#include <windows.h>
#include <wrl/client.h>
#ifdef __MINGW32__
__CRT_UUID_DECL(ICoreWebView2NavigationStartingEventHandler, 0x9adbe429, 0xf36d, 0x432b, 0x9d, 0xdc, 0xf8,
                0x88, 0x1f, 0xbd, 0x76, 0xe3)
__CRT_UUID_DECL(ICoreWebView2NavigationCompletedEventHandler, 0xd33a35bf, 0x1c49, 0x4f98, 0x93, 0xab, 0x0,
                0x6e, 0x5, 0x33, 0xfe, 0x1c)
__CRT_UUID_DECL(ICoreWebView2WebMessageReceivedEventHandler, 0x57213f19, 0xe6, 0x49fa, 0x8e, 0x7, 0x89,
                0x8e, 0xa0, 0x1e, 0xcb, 0xd2)
__CRT_UUID_DECL(ICoreWebView2CreateCoreWebView2ControllerCompletedHandler, 0x6c4819f3, 0xc9b7, 0x4260,
                0x81, 0x27, 0xc9, 0xf5, 0xbd, 0xe7, 0xf6, 0x8c)
__CRT_UUID_DECL(ICoreWebView2CreateCoreWebView2EnvironmentCompletedHandler, 0x4e8a3389, 0xc9d8, 0x4bd2,
                0xb6, 0xb5, 0x12, 0x4f, 0xee, 0x6c, 0xc1, 0x4d)
#endif
using Microsoft::WRL::ComPtr;
namespace {
constexpr auto url = L"http://127.0.0.1:8792/";
constexpr auto cls = L"LIBSDXAgentWorkspace";
HWND window;
ComPtr<ICoreWebView2Controller> controller;
ComPtr<ICoreWebView2> view;

template <class Interface, class A, class B> class Callback final : public Interface {
    ULONG refs = 1;
    std::function<HRESULT(A, B)> fn;

  public:
    explicit Callback(std::function<HRESULT(A, B)> f) : fn(std::move(f)) {}
    ULONG STDMETHODCALLTYPE AddRef() override { return ++refs; }
    ULONG STDMETHODCALLTYPE Release() override {
        const ULONG left = --refs;
        if (!left)
            delete this;
        return left;
    }
    HRESULT STDMETHODCALLTYPE QueryInterface(REFIID iid, void **p) override {
        if (!p)
            return E_POINTER;
        *p = nullptr;
        if (iid != __uuidof(IUnknown) && iid != __uuidof(Interface))
            return E_NOINTERFACE;
        *p = static_cast<Interface *>(this);
        AddRef();
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE Invoke(A a, B b) override { return fn(a, b); }
};
template <class I, class A, class B, class F> ComPtr<I> handler(F fn) {
    ComPtr<I> p;
    p.Attach(new Callback<I, A, B>(fn));
    return p;
}
void resize() {
    if (controller) {
        RECT rect;
        GetClientRect(window, &rect);
        controller->put_Bounds(rect);
    }
}
HRESULT fallback() {
    wchar_t buf[MAX_PATH];
    GetModuleFileNameW(nullptr, buf, MAX_PATH);
    std::wstring path(buf);
    path.resize(path.find_last_of(L'\\') + 1);
    ShellExecuteW(nullptr, L"open", (path + L"libs-dx-monitor.exe").c_str(), nullptr, path.c_str(),
                  SW_SHOW);
    PostMessageW(window, WM_CLOSE, 0, 0);
    return S_OK;
}
HRESULT initView(HRESULT hr, ICoreWebView2Controller *c) {
    if (FAILED(hr) || !c || !IsWindow(window))
        return fallback();
    controller = c;
    controller->get_CoreWebView2(&view);
    if (!view)
        return fallback();
    resize();
    ComPtr<ICoreWebView2Settings> settings;
    view->get_Settings(&settings);
    settings->put_AreDevToolsEnabled(FALSE);
    settings->put_AreDefaultContextMenusEnabled(FALSE);
    EventRegistrationToken tok{};
    auto navigation = handler<ICoreWebView2NavigationStartingEventHandler, ICoreWebView2 *,
                              ICoreWebView2NavigationStartingEventArgs *>([](auto *, auto *args) {
        LPWSTR uri = nullptr;
        args->get_Uri(&uri);
        if (!uri || std::wstring(uri).rfind(url, 0) != 0)
            args->put_Cancel(TRUE);
        CoTaskMemFree(uri);
        return S_OK;
    });
    view->add_NavigationStarting(navigation.Get(), &tok);
    auto done = handler<ICoreWebView2NavigationCompletedEventHandler, ICoreWebView2 *,
                        ICoreWebView2NavigationCompletedEventArgs *>([](auto *, auto *args) {
        BOOL ok = FALSE;
        args->get_IsSuccess(&ok);
        if (!ok)
            SetTimer(window, 1, 2500, nullptr);
        return S_OK;
    });
    view->add_NavigationCompleted(done.Get(), &tok);
    auto alert = handler<ICoreWebView2WebMessageReceivedEventHandler, ICoreWebView2 *,
                         ICoreWebView2WebMessageReceivedEventArgs *>([](auto *, auto *args) {
        LPWSTR msg = nullptr;
        if (SUCCEEDED(args->TryGetWebMessageAsString(&msg)) && msg && wcscmp(msg, L"weak") == 0) {
            MessageBeep(MB_ICONWARNING);
            FLASHWINFO info{sizeof(FLASHWINFO), window, FLASHW_TRAY, 4, 0};
            FlashWindowEx(&info);
        }
        CoTaskMemFree(msg);
        return S_OK;
    });
    view->add_WebMessageReceived(alert.Get(), &tok);
    controller->put_IsVisible(TRUE);
    view->Navigate(url);
    return S_OK;
}
HRESULT initEnv(HRESULT hr, ICoreWebView2Environment *e) {
    auto cb = handler<ICoreWebView2CreateCoreWebView2ControllerCompletedHandler, HRESULT,
                      ICoreWebView2Controller *>(initView);
    if (FAILED(hr) || !e || FAILED(e->CreateCoreWebView2Controller(window, cb.Get())))
        return fallback();
    return S_OK;
}
LRESULT CALLBACK dispatch(HWND h, UINT m, WPARAM wp, LPARAM lp) {
    switch (m) {
    case WM_SIZE:
        resize();
        break;
    case WM_SETFOCUS:
        if (controller)
            controller->MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
        break;
    case WM_TIMER:
        KillTimer(h, 1);
        if (view)
            view->Navigate(url);
        break;
    case WM_DESTROY:
        if (controller)
            controller->Close();
        view.Reset();
        controller.Reset();
        PostQuitMessage(0);
        return 0;
    }
    return DefWindowProcW(h, m, wp, lp);
}
} // namespace
int WINAPI WinMain(HINSTANCE instance, HINSTANCE, LPSTR, int) {
    if (HWND old = FindWindowW(cls, nullptr)) {
        ShowWindow(old, IsIconic(old) ? SW_RESTORE : SW_SHOW);
        SetForegroundWindow(old);
        return 0;
    }
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    if (FAILED(CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED)))
        return 1;
    WNDCLASSW wc{};
    wc.hInstance = instance;
    wc.lpfnWndProc = dispatch;
    wc.lpszClassName = cls;
    wc.hCursor = LoadCursor(nullptr, IDC_ARROW);
    wc.hbrBackground = (HBRUSH)(COLOR_WINDOW + 1);
    RegisterClassW(&wc);
    window = CreateWindowW(cls, L"LIBS-DX  ·  仪器智能体", WS_OVERLAPPEDWINDOW, CW_USEDEFAULT,
                           CW_USEDEFAULT, 1320, 850, nullptr, nullptr, instance, nullptr);
    if (!window)
        return 1;
    ShowWindow(window, SW_SHOWMAXIMIZED);
    auto dll = LoadLibraryExW(L"WebView2Loader.dll", nullptr,
                              LOAD_LIBRARY_SEARCH_APPLICATION_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32);
    auto create = dll ? reinterpret_cast<decltype(&CreateCoreWebView2EnvironmentWithOptions)>(
                            GetProcAddress(dll, "CreateCoreWebView2EnvironmentWithOptions"))
                      : nullptr;
    auto cb = handler<ICoreWebView2CreateCoreWebView2EnvironmentCompletedHandler, HRESULT,
                      ICoreWebView2Environment *>(initEnv);
    wchar_t data[MAX_PATH];
    ExpandEnvironmentStringsW(L"%LOCALAPPDATA%\\LIBS-DX-Monitor\\agent-profile", data, MAX_PATH);
    if (!create || FAILED(create(nullptr, data, nullptr, cb.Get())))
        fallback();
    MSG msg{};
    while (GetMessageW(&msg, nullptr, 0, 0) > 0) {
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    CoUninitialize();
    return 0;
}
