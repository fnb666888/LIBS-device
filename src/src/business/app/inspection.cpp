#include <winsock2.h>
#include <ws2tcpip.h>
#include "libs/business/app/runtime.hpp"
#include "libs/business/shared/time_util.hpp"
#include <algorithm>
#include <cmath>
#include <filesystem>
#include <fstream>
#include <sstream>

namespace business::app {
using namespace inspection;
namespace {
using json::Value;
using namespace std::chrono_literals;
libs::Error problem(const std::string& message) {
    return libs::Error::make(libs::ErrorKind::device, "inspection_blocked", message);
}
int number(const Value& v, int low, int high) {
    const double f = v.as_number(-1);
    return f>=low && f<=high && std::floor(f)==f ? static_cast<int>(f) : 0;
}
bool recent(const Value& state, Tick now, Tick max_age) {
    const auto t = state["observed_ms"].as_number(-1);
    return t>0 && now>=t && now-t<=max_age;
}
bool laser_off(const Value& r, Tick now) {
    const auto& l=r["laser"];
    return recent(l,now,3200) && l["work_state"].as_number(-1)==0 && !l["q_gate_open"].as_bool(true)
        && l["interlock_1"].as_bool() && l["interlock_2"].as_bool() && !l["emergency_stop"].as_bool(true)
        && !l["overtemperature"].as_bool(true) && l["fault_bits"].as_number(-1)==0;
}
struct Config {
    Policy policy;
    Layout layout;
    bool automatic=false, forward_right=false, calibrated=false, network=false, events=false;
    int travel=0, ttl=0, port=0;
    double hz=0;
    std::string model[2];
    sockaddr_in local{};
    in_addr source{};
    std::string missing;
    void require(bool ready,const std::string& key) {
        if (!ready) { if (!missing.empty()) missing+="、"; missing+=key; }
    }
    std::string name(int point) const {
        if (!point_bit(point)) return "";
        return point==1?"A":"B";
    }
    bool forward(int from,int to) const {return layout.rightward(from,to)==forward_right;}
    void parse(const Value& c,const config::SiteConfig& site) {
        automatic=c["automatic"].as_bool();
        events=c["feed_mode"].as_string()=="events";
        require(!c.has("feed_mode") || events || c["feed_mode"].as_string()=="snapshot","来料协议");
        const auto& m=site.motor;
        require(site.laser.enabled && site.spectrometer.enabled && site.spectrometer.wait_for_laser_trigger &&
            site.rangefinder.serial.enabled && m.connection.serial.enabled && m.jog_ms, "设备与外触发配置");
        calibrated=c["layout_version"].as_number()==4;
        require(!c.has("layout_version") || calibrated,"请按 A、B 带重新核对标定");
        if (calibrated) {
            forward_right=c["forward_direction"].as_string()=="right";
            require(forward_right || c["forward_direction"].as_string()=="left","正转方向");
            hz=c["jog_hz"].as_number();
            require(hz>=0.1 && hz<=50,"标定频率");
            layout.active_low=c["di_active_low"].as_bool();
            layout.a_left=c["a_side"].as_string()=="left";
            require(layout.a_left || c["a_side"].as_string()=="right","A/B 左右位置");
            unsigned used_inputs=0;
            for (int i=0;i<2;++i) {
                const auto n=std::to_string(i+1);
                const auto pin=c["di_"+n].as_number(-1);
                const unsigned input=pin>=0 && pin<16 && std::floor(pin)==pin ? 1u<<int(pin) : 0;
                layout.sensor[i]=input;
                require(!(used_inputs&input),"重复的到位输入"); used_inputs|=input;
                const auto& branch=c["model_"+n].as_string();model[i]=branch;
                require(branch.empty() || branch=="oxide" || branch=="sulfide", "矿种模型");
                policy.empty[i]=number(c["empty_"+n+"_mm"],21,65534);
                policy.valid_min[i]=number(c["min_"+n+"_mm"],1,65534);
                policy.valid_max[i]=number(c["max_"+n+"_mm"],1,65534);
                require(input!=0,name(i+1)+" 带到位反馈");
                require(policy.empty[i] && policy.valid_min[i] && policy.valid_min[i]<policy.valid_max[i] &&
                        policy.valid_min[i]<=policy.empty[i]-20 && policy.valid_max[i]>=policy.empty[i]-100,
                        name(i+1)+" 带空带与可测窗口");
            }
            require(c["endpoints_verified"].as_bool() && c["di_active_low"].is_bool(),"现场到位核验");
            for (int i=0;i<2;++i) for (int j=0;j<2;++j) if (i!=j) {
                const auto pair=std::to_string(i+1)+std::to_string(j+1);
                layout.duration[i][j]=number(c["travel_"+pair+"_ms"],100,50000);
                require(layout.duration[i][j],name(i+1)+"→"+name(j+1)+" 时间");
            }
        } else {
            require(m.forward_limit_mask && m.reverse_limit_mask && c["endpoints_verified"].as_bool(),"A/B 到位反馈");
            forward_right=c["forward_to"].as_string()=="B";
            travel=number(c["travel_timeout_ms"],100,50000);
            require((forward_right || c["forward_to"].as_string()=="A") && travel,"移位方向和最长行程时间");
            policy.empty[0]=number(c["empty_a_mm"],21,65534);policy.empty[1]=number(c["empty_b_mm"],21,65534);
            require(policy.empty[0] && policy.empty[1],"两带空带标定");
            policy.min_distance=number(c["valid_min_mm"],1,65534); policy.max_distance=number(c["valid_max_mm"],1,65534);
            require(policy.min_distance && policy.max_distance>policy.min_distance,"可测距离窗口");
            model[0]=c["model_a"].as_string(); model[1]=c["model_b"].as_string();
            for (const auto& branch:model) require(branch.empty() || branch=="oxide" || branch=="sulfide", "矿种模型");
        }
        policy.round_ms=1000LL*number(c["round_s"],1,86400); policy.dwell_ms=1000LL*number(c["dwell_s"],1,86400);
        require(policy.round_ms && policy.dwell_ms,"轮次与驻留时长");
        port=number(c["port"],1024,65535); ttl=number(c["ttl_ms"],500,60000);
        local.sin_family=AF_INET; local.sin_port=htons(static_cast<u_short>(port));
        network=port && ttl && inet_pton(AF_INET,c["listen_ipv4"].as_string().c_str(),&local.sin_addr)==1 &&
            local.sin_addr.s_addr && inet_pton(AF_INET,c["source_ipv4"].as_string().c_str(),&source)==1 && source.s_addr;
        require(network,"来料信号源");
    }
    void read(const std::string& file, const config::SiteConfig& site) {
        std::ifstream in(file, std::ios::binary);
        std::ostringstream bytes; bytes << in.rdbuf(); Value c;
        if (!in || !json::parse(bytes.str(),c).ok || !c.is_object()) { missing="巡检配置 inspection.json"; return; }
        parse(c,site);
    }
    int endpoint(const Value& motor) const {
        if (calibrated) {
            if (!motor["input_word"].is_number()) return 0;
            const int p=layout.locate(static_cast<unsigned>(motor["input_word"].as_number()));
            return p;
        }
        if (!motor["forward_limit"].is_bool() || !motor["reverse_limit"].is_bool()) return 0;
        const bool f=motor["forward_limit"].as_bool(), r=motor["reverse_limit"].as_bool();
        if (f==r) return 0;
        return f==forward_right ? 2 : 1;
    }
};
} // namespace

struct Inspection::Impl {
    Runtime& rt;
    const std::string path,hold;
    Config cfg;
    std::atomic<bool> enabled{false}, closing{false}, revoked{false}, ending{false};
    std::thread worker;
    std::mutex step_mutex, snapshot_mutex, signal_mutex, frame_mutex;
    Value snapshot=json::object();
    std::vector<std::pair<Tick,bool>> outcomes;
    SOCKET socket_=INVALID_SOCKET;
    bool winsock=false;
    Feed feed;
    Schedule preview_plan;
    Tick next_bind=0, move_until=0, next_range=0, began=0;
    int target=0, moving=0, origin=0, position=0, signal=-1;
    Schedule plan;
    measurement::FireParameters params;
    measurement::MeasurementStatus initial;
    bool measuring=false, have_params=false, stopping_move=false;
    std::string task, phase, detail;
    explicit Impl(Runtime& owner,const std::string& dir):rt(owner),path(dir+"/inspection.json"),hold(dir+"/inspection.hold") {}
    ~Impl() { close_input(); if (winsock) WSACleanup(); }
    // The worker owns the socket even without a Qt session. Only this small copy is
    // exposed to status readers; never hold a UI lock while receiving a datagram.
    Value input_view=json::object(), history=json::array();
    std::atomic<int> last_wire_mask{-1};
    bool test_feed=false, temporary=false;
    Tick refresh_config=0, production_since=0;
    void report_input(bool preview, int error=0) {
        auto v=json::object();
        v.set("listening",socket_!=INVALID_SOCKET);v.set("preview",preview);
        v.set("configured",cfg.network);v.set("port",cfg.port);v.set("temporary",temporary);
        v.set("feed_mask",last_wire_mask.load());v.set("event_count",double(feed.event_count));
        v.set("test",test_feed);v.set("sent_ms",double(feed.stamp));v.set("history",history);
        if (error) v.set("socket_error",error);
        if (feed.event_count) {
            v.set("event",feed.event_start?"start":"end");v.set("belt",cfg.name(feed.event_belt));
        }
        std::lock_guard<std::mutex> lock(snapshot_mutex);input_view=std::move(v);
    }
    void close_input() {
        if (socket_!=INVALID_SOCKET) closesocket(socket_);
        socket_=INVALID_SOCKET; feed={};preview_plan={};test_feed=false;last_wire_mask=-1;
        history=json::array();next_bind=0;
    }
    void reset_input(bool preview) {
        close_input();
        production_since=preview?0:wall_clock_ms();
        if (cfg.network) read_feed(preview); else report_input(preview);
    }
    void apply_idle_config(const Config& next, bool transient=false) {
        const bool same=cfg.network && next.network && cfg.local.sin_addr.s_addr==next.local.sin_addr.s_addr &&
            cfg.source.s_addr==next.source.s_addr && cfg.port==next.port && cfg.events==next.events && cfg.ttl==next.ttl;
        cfg=next;temporary=transient;preview_plan={};
        if (!same || socket_==INVALID_SOCKET) reset_input(true);
        else report_input(true); // Edits unrelated to networking must not lose a start event.
    }
    int read_feed(bool preview=false) {
        std::lock_guard<std::mutex> lock(signal_mutex);
        const auto now=monotonic_ms();
        bool changed=false;
        auto failed=[&](int error){
            close_input();next_bind=now+3000;report_input(preview,error);return -1;
        };
        if (!cfg.network) return -1;
        if (socket_==INVALID_SOCKET) {
            if (now<next_bind) return -1;
            if (!winsock) return failed(WSANOTINITIALISED);
            socket_=socket(AF_INET,SOCK_DGRAM,IPPROTO_UDP); u_long nonblocking=1;
            if (socket_==INVALID_SOCKET || ioctlsocket(socket_,FIONBIO,&nonblocking) ||
                bind(socket_,reinterpret_cast<const sockaddr*>(&cfg.local),sizeof(cfg.local)))
                return failed(WSAGetLastError());
            changed=true;
        }
        for (int i=0;i<32;++i) {
            char buf[1024]; sockaddr_in peer{}; int length=sizeof(peer);
            int n=recvfrom(socket_,buf,sizeof(buf),0,reinterpret_cast<sockaddr*>(&peer),&length);
            if (n==SOCKET_ERROR) {
                const int error=WSAGetLastError();
                if (error==WSAEMSGSIZE || error==WSAECONNRESET) continue;
                if (error!=WSAEWOULDBLOCK) return failed(error);
                break;
            }
            if (peer.sin_addr.s_addr!=cfg.source.s_addr) continue;
            Value v;
            if (!json::parse(std::string(buf,n),v).ok) continue;
            // A queued/delayed start from before activation cannot arm a new run.
            if (!preview && v["sent_ms"].as_number()<production_since) continue;
            const auto received=wall_clock_ms();
            if (!feed.accept(v,rt.config().station_id,received,now,cfg.ttl,preview,cfg.events)) continue;
            changed=true;test_feed=v["test"].as_bool();
            if (feed.event_count) {
                auto ack=json::object();
                ack.set("ack",v["event"]);ack.set("belt",v["belt"]);ack.set("sent_ms",v["sent_ms"]);
                ack.set("mask",feed.mask);ack.set("preview",preview);ack.set("count",double(feed.event_count));
                const auto text=json::stringify(ack);
                const auto sent=sendto(socket_,text.data(),int(text.size()),0,reinterpret_cast<sockaddr*>(&peer),length);
                ack.set("ack_sent",sent==int(text.size()));ack.set("received_ms",double(received));ack.set("test",test_feed);
                if (history.as_array().size()==8) history.as_array().erase(history.as_array().begin());
                history.push_back(ack);
                rt.log().write(logging::RecordKind::state_change,preview?"静止来料预览":"自动巡检来料",ack);
            }
            if (!preview && guarded_belt && !(feed.mask&point_bit(guarded_belt))) revoked=true;
        }
        const int mask=feed.current(now);
        if (mask!=last_wire_mask.exchange(mask) || changed) report_input(preview);
        return mask;
    }
    int guarded_belt=0;
    void drain() {
        std::lock_guard<std::mutex> lock(frame_mutex);
        const Tick gap=std::max<Tick>(2000,3000/std::max(1u,params.laser.frequency_hz));
        for (auto item:outcomes) plan.frame(item.first,item.second,gap);
        outcomes.clear();
    }
    std::string id() const {
        return task+"-"+cfg.name(plan.belt)+"-v"+std::to_string(plan.visit)+"-r"+std::to_string(plan.round);
    }
    void publish(const std::string& state,const std::string& reason) {
        const bool changed=state!=phase || reason!=detail;
        phase=state;detail=reason;
        Value v=json::object();const auto now=monotonic_ms();
        v.set("active",enabled.load());v.set("phase",phase);v.set("detail",reason);
        v.set("task_id",task); v.set("started_ms",double(began));v.set("setup_missing",cfg.missing);
        v.set("position",cfg.name(position));v.set("target",cfg.name(target));v.set("feed_mask",signal<0?-1:last_wire_mask.load());
        v.set("point",position);v.set("target_point",target);
        v.set("position_state",moving ? "moving_"+cfg.name(origin)+"_to_"+cfg.name(moving) :
            position ? "at_"+cfg.name(position) : std::string("unknown"));
        if (moving) v.set("from_belt",cfg.name(origin));
        v.set("visit",int(plan.visit));v.set("round",int(plan.round));v.set("frames",int(plan.frames));
        v.set("failed",int(plan.rejected));v.set("acquired_ms",double(plan.acquired));
        v.set("round_ms",double(cfg.policy.round_ms));v.set("dwell_ms",double(cfg.policy.dwell_ms));
        if (plan.dual_since>=0) v.set("remaining_ms",double(std::max<Tick>(0,cfg.policy.dwell_ms-(now-plan.dual_since))));
        if (plan.belt) v.set("inspection_id",id());
        if (!enabled && began) v.set("ended_ms",double(wall_clock_ms()));
        { std::lock_guard<std::mutex> lock(snapshot_mutex); snapshot=v; }
        if (changed) rt.log().write(logging::RecordKind::state_change,"巡检："+reason,v);
    }
    void finish_round(const std::string& why) {
        if (!plan.belt || (!plan.frames && !plan.rejected)) return;
        auto v=json::object(); v.set("inspection_id",id());v.set("reason",why);
        v.set("belt",cfg.name(plan.belt));v.set("point",plan.belt);
        v.set("frames",int(plan.frames)); v.set("rejected",int(plan.rejected));
        v.set("acquired_ms",double(plan.acquired)); v.set("complete",plan.acquired>=cfg.policy.round_ms);
        v.set("ended_ms",double(wall_clock_ms()));
        rt.log().write(logging::RecordKind::state_change,"巡检轮次汇总",v);
        plan.advance();
    }
    bool halt_laser() {
        if (!measuring) return !rt.measurement()->stop_unconfirmed();
        revoked=true;
        auto result=rt.measurement()->stop();
        measuring=false; guarded_belt=0; drain(); plan.pause(); next_range=monotonic_ms();
        return result.ok() && rt.measurement()->status().stop_confirmation==measurement::StopConfirmation::confirmed;
    }
    void persist_hold(const std::string& why) {
        std::ofstream f(hold,std::ios::binary|std::ios::trunc); f<<why; f.flush();
        if (!f) rt.log().write(logging::RecordKind::exception_recovery,"未能保存巡检停用状态");
    }
    bool terminate(std::string why,bool latch) {
        ending=true;enabled=false; revoked=true;
        bool motion_ok=true;
        if (moving) {
            rt.motor_command("stop");
            const Tick end=monotonic_ms()+3000;
            while (!rt.motor_status()["stopped"].as_bool() && monotonic_ms()<end) std::this_thread::sleep_for(50ms);
            motion_ok=rt.motor_status()["stopped"].as_bool();
            if (!motion_ok) { why+="；电机停机未确认";latch=true; }
            moving=0;position=0;
        }
        const bool safe=halt_laser();
        if (!safe) { why+="；激光停机未确认"; latch=true; }
        if (latch) persist_hold(why);
        if (closing || rt.shutdown_requested()) close_input(); else reset_input(true);
        finish_round(why);position=origin=target=0;signal=-1;
        const auto s=rt.measurement()->status();
        Value totals=json::object();totals.set("task_id",task);totals.set("reason",why);
        totals.set("ended_ms",double(wall_clock_ms()));totals.set("started_ms",double(began));
        totals.set("captured",double(s.shots_captured-initial.shots_captured));
        totals.set("failed",double(s.shots_failed-initial.shots_failed));
        totals.set("written",double(s.disk_writes_ok-initial.disk_writes_ok));
        totals.set("write_failed",double(s.disk_writes_failed-initial.disk_writes_failed));
        totals.set("stop_confirmation",measurement::to_json(s)["stop_confirmation"]);
        rt.log().write(logging::RecordKind::state_change,"巡检任务结束",totals);
        publish(latch?"fault":"idle",why);ending=false;return safe && motion_ok;
    }
    void fail(const std::string& why) { terminate(why,true); }
    void wait(const std::string& state,const std::string& reason) {
        if (!halt_laser()) { fail("暂停失败"); return; }
        publish(state,reason);
    }
    void begin() {
        plan={};position=target=moving=0;signal=-1;next_bind=0;have_params=false;
        began=wall_clock_ms();task=rt.config().station_id+"-"+std::to_string(began);
        initial=rt.measurement()->status();temporary=false;refresh_config=0;
        reset_input(!cfg.missing.empty());enabled=true;
        publish(cfg.missing.empty()?"starting":"setup",cfg.missing.empty()?"正在核对巡检条件":"等待配置："+cfg.missing);
    }
    bool can_acquire(int belt,Tick after,Tick deadline) {
        if (revoked || !enabled || closing || rt.shutdown_requested()) return false;
        const auto mask=read_feed(); const auto r=rt.device_readings(); const auto now=monotonic_ms();
        const auto& m=r["motor"]; const auto& d=r["rangefinder"];
        const bool allow=mask>0 && (mask&point_bit(belt)) && !((mask & (mask-1)) && deadline>0 && now>=deadline) &&
            cfg.endpoint(m)==belt && m["stopped"].as_bool() && m["fault_code"].as_number(-1)==0 &&
            recent(m,now,800) && recent(d,now,2200) && d["observed_ms"].as_number()>after &&
            cfg.policy.measurable(belt,int(d["distance_mm"].as_number(-1)));
        if (!allow) revoked=true;
        return allow && !revoked && enabled && !closing;
    }
    void start_measure() {
        const int b=position; const Tick after=next_range;
        const Tick deadline=plan.dual_since<0 ? 0 : plan.dual_since+cfg.policy.dwell_ms;
        revoked=false;guarded_belt=b;
        const auto& branch=cfg.model[b-1];
        if (!branch.empty() && rt.prediction()->status()["branch"].as_string()!=branch) {
            const auto set=rt.prediction()->configure(true,branch);
            if (!set) {fail(set.error().message);return;}
        }
        auto p=params;p.inspection_id=id();p.belt=cfg.name(b);p.point=b;
        p.permit=[this,b,after,deadline]{return can_acquire(b,after,deadline);};
        p.frame_outcome=[this](bool ok){
            std::lock_guard<std::mutex> lock(frame_mutex);
            outcomes.emplace_back(monotonic_ms(),ok);
        };
        publish("preparing","已判矿，复核门禁与光谱仪布防");
        const auto started=rt.start_measurement(p);
        if (!started) {
            guarded_belt=0;
            if (!rt.measurement()->stop_unconfirmed() && (started.error().code=="inspection_cancelled" ||
                (revoked && (started.error().code=="capture_cancelled" || started.error().code=="capture_not_armed")))) {
                next_range=monotonic_ms();publish("waiting_range","准备已取消，重新判矿");return;
            }
            fail(started.error().message);return;
        }
        measuring=true;
        if (!p.permit()) { wait("waiting_range","条件已变化，重新判矿");return; }
        publish("measuring","光谱采集中");
    }
    void move_to(int belt) {
        if (!halt_laser()) { fail("换带前停机失败");return; }
        finish_round("切换传送带");
        rt.measurement()->refresh_gate();
        if (!laser_off(rt.device_readings(),monotonic_ms())) {fail("换带前激光关闭未确认");return;}
        if (!enabled || closing || rt.shutdown_requested()) return;
        const int mask=read_feed(); if (mask<=0 || !(mask&point_bit(belt))) return;
        const auto direction=cfg.forward(position,belt)?"forward":"reverse";
        const auto ms=cfg.calibrated ? cfg.layout.travel(position,belt) : cfg.travel;
        if (cfg.calibrated) {
            const auto profile=rt.motor_jog_profile();
            if (!profile || std::abs(profile.value()["forward_hz"].as_number()-cfg.hz)>0.01 ||
                std::abs(profile.value()["reverse_hz"].as_number()-cfg.hz)>0.01) {
                fail("点动频率与标定频率不符，请核对移动时间");return;
            }
        }
        if (!enabled || closing || rt.shutdown_requested() || cfg.endpoint(rt.motor_status())!=position) return;
        const auto moved=rt.motor_command(direction,static_cast<unsigned>(ms));
        if (!moved) {fail(moved.error().message);return;}
        origin=position;moving=belt;position=0;plan.belt=0;plan.dual_since=-1;stopping_move=false;
        move_until=monotonic_ms()+ms+3000;
        publish("moving",cfg.name(origin)+" 带 → "+cfg.name(belt)+" 带 · 移位中，激光关闭");
    }
    void tick_move(const Value& r,Tick now) {
        const auto& m=r["motor"];
        // After the drive acknowledges a limit stop its last running sample is deliberately cleared.
        if (m["stop_pending"].as_bool() && !m.has("fault_code") && now<move_until && laser_off(r,now)) return;
        if (!laser_off(r,now) || !recent(m,now,800) || m["fault_code"].as_number(-1)!=0 ||
            !m["communication_control"].as_bool() || now>move_until ||
            (m["forward_limit"].as_bool() && m["reverse_limit"].as_bool())) {
            fail("移位异常：检查激光关机回读、行程与变频器");return;
        }
        if (signal<0) { fail("移位中来料信号失效，停止并核实位置"); return; }
        if (cfg.events && !(signal & point_bit(moving))) {fail("移位途中目标带来料结束，停机并核实位置");return;}
        const auto where=cfg.endpoint(m);
        if (where==moving && m["jog_requested"].as_bool() && !stopping_move) {
            stopping_move=true;
            if (!rt.motor_command("stop")) fail("到位后电机停止失败");
            return;
        }
        if (m["stopped"].as_bool()) {
            if (m.has("jog_error") && m["jog_error"].as_string()!="点动方向的限位已触发") {
                fail(m["jog_error"].as_string());return;
            }
            if (where!=moving) { fail("电机已停但目标带未到位"); return; }
            position=where; origin=moving=0; next_range=now; plan.arrive(position,signal,now);
            publish("waiting_range",cfg.name(position)+" 带已到位，等待本带新测距");
        }
    }
    void tick() {
        if (!cfg.missing.empty()) {
            read_feed(true);
            if (monotonic_ms()<refresh_config) return;
            refresh_config=monotonic_ms()+3000;
            Config updated;updated.read(path,rt.config());
            if (!updated.automatic) return;
            if (!updated.missing.empty()) {
                apply_idle_config(updated);publish("setup","等待配置："+cfg.missing);return;
            }
            cfg=updated;reset_input(false);
        }
        signal=read_feed();
        const auto r=rt.device_readings();const auto now=monotonic_ms();const auto& m=r["motor"];
        if (moving) {tick_move(r,now);return;}
        drain();
        const auto s=rt.measurement()->status();
        if (s.stop_confirmation==measurement::StopConfirmation::unconfirmed ||
            (measuring && !s.running && (s.faulted || !revoked))) {
            fail(s.last_error_message.empty()?"测量异常终止或停机未确认":s.last_error_message);return;
        }
        if (measuring && revoked) {wait("waiting_range","许可已撤回，等待下一次有效观测");return;}
        const int where=cfg.endpoint(m);
        if (!where || !recent(m,now,800) || !m["stopped"].as_bool() || m["fault_code"].as_number(-1)!=0 ||
            (position && where!=position)) {
            if (position || measuring) fail("停稳或到位反馈丢失");
            else publish("waiting_position","等待唯一到位信号和电机停稳");
            return;
        }
        if (!position) {position=where;plan.arrive(where,signal,now);next_range=now;}
        target=plan.select(signal,position,now,cfg.policy);
        if (plan.acquired>=cfg.policy.round_ms) {
            if (!halt_laser()) { fail("满轮停机失败");return; }
            finish_round("达到采集时长");publish("round_end","本轮已结束，复核来料");return;
        }
        if (target==0) {
            if (cfg.events && signal==0 && plan.belt && (measuring || plan.frames || plan.rejected)) {
                if (!halt_laser()) {fail("来料结束，停机未确认");return;}
                finish_round("来料结束");
            }
            next_range=now;
            wait(signal<0?"waiting_signal":"waiting_feed",signal<0?"等待有效来料报文":"当前无来料，原位等待");return;
        }
        if (!have_params) {
            const auto fp=rt.parameter_service().fire_parameters(json::object());
            if (!fp) { fail(fp.error().message);return; }
            params=fp.value();params.override_delay=params.override_timeout=params.override_integration=true;
            have_params=true;
        }
        if (!rt.monitor()->latest().allowed) {fail("安全门禁未放行："+rt.monitor()->latest().detail);return;}
        if (target!=position) {move_to(target);return;}
        const auto& d=r["rangefinder"];
        if (!d["opened"].as_bool() || d.has("error")) {fail("测距通信中断，恢复后请核实并重新启用");return;}
        if (!recent(d,now,2200) || d["observed_ms"].as_number()<=next_range || !d["distance_mm"].is_number()) {
            wait("waiting_range","等待本带有效新测距");return;
        }
        if (!cfg.policy.measurable(position,int(d["distance_mm"].as_number()))) {
            wait("waiting_material","料层或可测距离超窗，继续测距");return;
        }
        if (!measuring) start_measure(); else publish("measuring","光谱采集中");
    }
    void run() {
        while (!closing) {
            if (enabled) {
                std::lock_guard<std::mutex> step(step_mutex);
                try { if (enabled && !closing && !rt.shutdown_requested()) tick(); }
                catch (const std::exception& e) { fail(std::string("巡检异常：")+e.what()); }
            }
            if (!enabled) {
                std::lock_guard<std::mutex> step(step_mutex);
                if (!enabled && !ending && !closing && cfg.network) read_feed(true);
            }
            std::this_thread::sleep_for(50ms);
        }
    }
};

Inspection::Inspection(Runtime& rt,std::string dir):impl_(std::make_unique<Impl>(rt,dir)) {}
Inspection::~Inspection() { shutdown(); }
void Inspection::launch() {
    auto& x=*impl_;
    WSADATA w{};x.winsock=WSAStartup(MAKEWORD(2,2),&w)==0;
    x.cfg.read(x.path,x.rt.config());
    if (x.cfg.automatic && !std::filesystem::exists(x.hold)) x.begin();
    else {
        x.reset_input(true);
        x.publish("idle",std::filesystem::exists(x.hold)?"已停用，等待本机重新启用":"静止调参");
    }
    x.worker=std::thread([&x]{x.run();});
}
void Inspection::shutdown() {
    auto& x=*impl_;x.closing=true;x.revoked=true;
    if (x.worker.joinable()) x.worker.join();
    if (x.enabled || x.measuring || x.moving) x.terminate("工控机服务退出",false);
}
bool Inspection::active() const {return impl_->enabled || impl_->ending;}
json::Value Inspection::status() const {
    std::lock_guard<std::mutex> l(impl_->snapshot_mutex);
    auto out=impl_->snapshot;out.set("feed_input",impl_->input_view);return out;
}
libs::Result<json::Value> Inspection::calibration(const Value& args) {
    auto& x=*impl_;
    const auto& op=args["action"].as_string();
    if (active()) {
        if (op!="live" && op!="load") return problem("请先在主界面停止巡检，再修改标定");
        auto out=status()["feed_input"];out.set("readonly",true);out.set("station_id",x.rt.config().station_id);
        if (op=="load") {
            std::ifstream file(x.path,std::ios::binary);std::ostringstream bytes;bytes<<file.rdbuf();Value c=json::object();
            if (file && (!json::parse(bytes.str(),c).ok || !c.is_object())) return problem("巡检配置损坏");
            out.set("config",c);
        }
        return out;
    }
    std::lock_guard<std::mutex> step(x.step_mutex);
    if (active() || x.closing || x.rt.shutdown_requested()) return problem("当前不可标定");
    const auto r=x.rt.device_readings();const auto now=monotonic_ms();
    const auto& motor=r["motor"];const auto& dist=r["rangefinder"];
    auto out=json::object();
    out.set("station_id",x.rt.config().station_id);
    out.set("laser_off",laser_off(r,now));
    out.set("stopped",motor["stopped"].as_bool() && recent(motor,now,800));
    out.set("input_word",motor["input_word"]);
    if (out["stopped"].as_bool()) out.set("last_jog",motor["last_jog"]);
    if (recent(dist,now,2200) && dist["distance_mm"].is_number() && dist["opened"].as_bool()) {
        out.set("distance_mm",dist["distance_mm"]);out.set("sample_counter",dist["sample_counter"]);
        out.set("observed_ms",dist["observed_ms"]);
    }
    if (op=="load") {
        std::ifstream file(x.path,std::ios::binary);std::ostringstream bytes;bytes<<file.rdbuf();Value c=json::object();
        if (file && (!json::parse(bytes.str(),c).ok || !c.is_object())) return problem("巡检配置损坏，未覆盖原文件");
        out.set("config",c);
    } else if (op=="save" || op=="listen") {
        if (x.rt.measurement()->running() || motor["jog_requested"].as_bool() || motor["stop_pending"].as_bool())
            return problem("请先停止测量和点动");
        Value c=args["config"];
        if (!c.is_object() || c["layout_version"].as_number()!=4) return problem("缺少双带标定参数");
        Config draft;draft.parse(c,x.rt.config());
        if (op=="listen" && !draft.network) return problem("请填写本机和来料源 IPv4、UDP 端口与有效期");
        if (op=="save") {
            // Save a partial calibration without arming the machine, even across reboots.
            x.persist_hold("calibration");
            if (!std::filesystem::exists(x.hold)) return problem("不能保存静止调参状态");
            const auto temp=x.path+".tmp";
            std::ofstream f(temp,std::ios::binary|std::ios::trunc); f<<json::stringify(c,2);f.close();
            if (!f || !MoveFileExW(std::filesystem::u8path(temp).c_str(),std::filesystem::u8path(x.path).c_str(),
                    MOVEFILE_REPLACE_EXISTING|MOVEFILE_WRITE_THROUGH)) return problem("无法保存标定文件");
            out.set("missing",draft.missing);
        }
        if (op=="listen") {
            // Compatibility with an older Qt: temporary endpoints never replace the saved ones.
            x.apply_idle_config(draft,true);
            if (x.socket_==INVALID_SOCKET) {
                Config saved;saved.read(x.path,x.rt.config());x.apply_idle_config(saved);
                return problem("无法监听该地址，请检查本机 IP 和端口占用");
            }
        } else {
            x.apply_idle_config(draft);x.signal=-1;x.position=x.target=0;
            x.publish("idle",x.cfg.missing.empty()?"标定已保存，等待本机启用":"标定待完成："+x.cfg.missing);
        }
    } else if (op=="unlisten") {
        if (x.temporary) {Config saved;saved.read(x.path,x.rt.config());x.apply_idle_config(saved);}
    } else if (op!="live") return problem("未知标定操作");
    const auto input=status()["feed_input"];
    for(const auto& entry:input.as_object())out.set(entry.first,entry.second);
    if (x.socket_!=INVALID_SOCKET) {
        const int point=x.cfg.endpoint(motor);
        out.set("point",point);
        if (point && out["stopped"].as_bool()) out.set("position",x.cfg.name(point));
        if (x.feed.event_count) {
            out.set("event",x.feed.event_start?"start":"end");
            out.set("belt",std::string(1,char('A'+x.feed.event_belt-1)));
            out.set("event_count",double(x.feed.event_count));
            const int active=x.feed.mask;
            std::string decision;
            if (!active) {
                x.preview_plan={};decision="来料结束，返回待料";
            } else if (!point || !out["stopped"].as_bool()) {
                decision="等待确认当前位置与停稳";
                for (int i=1;i<=2;++i) if (active&point_bit(i))
                    decision+=" · 目标 "+x.cfg.name(i)+" 带";
            } else {
                const int target=x.preview_plan.select(active,point,now,x.cfg.policy);
                out.set("target_point",target);
                decision="当前 "+x.cfg.name(point)+" 带，目标 "+x.cfg.name(target)+" 带 · ";
                if (point!=target) decision+="需关光核实后移位";
                else if (!out["distance_mm"].is_number()) decision+="等待新测距";
                else if (!x.cfg.policy.empty[point-1]) decision+="尚未标定空带";
                else decision+=x.cfg.policy.measurable(point,int(out["distance_mm"].as_number()))?
                    "料层和距离符合，待核门禁":"料层或距离不符合";
            }
            out.set("decision",decision);
        }
    }
    return out;
}

libs::VoidResult Inspection::enable() {
    auto& x=*impl_; std::lock_guard<std::mutex> step(x.step_mutex);
    if (x.closing || !x.worker.joinable() || x.rt.shutdown_requested()) return problem("巡检服务未启动");
    if (x.enabled) return {};
    if (x.rt.measurement()->running() || x.rt.measurement()->stop_unconfirmed() ||
        x.rt.motor_status()["jog_requested"].as_bool() || x.rt.motor_status()["stop_pending"].as_bool())
        return problem("请先停止手动作业并核对停机状态");
    Config saved;saved.read(x.path,x.rt.config());
    if (!saved.automatic) return problem("请完成现场巡检配置后再启用");
    if (saved.calibrated && !saved.missing.empty()) return problem("标定未完成："+saved.missing);
    std::filesystem::remove(x.hold);x.cfg=saved;x.begin();return {};
}
libs::VoidResult Inspection::stop() {
    auto& x=*impl_;x.ending=true;x.revoked=true;x.enabled=false;
    std::lock_guard<std::mutex> step(x.step_mutex);
    x.persist_hold("operator_stop");
    if (!x.terminate("本机停止，静止调参",false)) return problem("激光或电机停机未确认");
    return {};
}
} // namespace business::app
