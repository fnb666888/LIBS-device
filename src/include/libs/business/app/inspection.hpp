#pragma once

#include <atomic>
#include <cstdint>
#include <memory>
#include <mutex>
#include <string>
#include "libs/business/shared/json/json.hpp"
#include "libs/error.hpp"

namespace business::app {
class Runtime;
namespace inspection {
using Tick = std::int64_t;
struct Policy {
    int empty[2]{};
    int valid_min[2]{}, valid_max[2]{};
    int min_distance = 0, max_distance = 0;
    Tick round_ms = 900000, dwell_ms = 1800000;
    bool measurable(int belt, int mm) const {
        if (belt < 1 || belt > 2 || mm <= 0) return false;
        const int low = valid_min[belt-1] ? valid_min[belt-1] : min_distance;
        const int high = valid_max[belt-1] ? valid_max[belt-1] : max_distance;
        if (mm < low || mm > high) return false;
        int h = empty[belt-1] - mm;
        return h >= 20 && h <= 100;
    }
};
// 位置 1=A，2=B。位掩码 3 表示两带同时来料。
constexpr int point_bit(int point) { return point>=1 && point<=2 ? 1<<(point-1) : 0; }
struct Layout {
    bool a_left=true;
    unsigned sensor[2]{};
    int duration[2][2]{};
    bool active_low=false;
    bool rightward(int from, int to) const { return (to>from)==a_left; }
    int locate(unsigned inputs) const;
    int travel(int from,int to) const;
};
struct Schedule {
    int belt = 0;
    Tick dual_since = -1, acquired = 0, previous_frame = -1;
    unsigned visit = 0, round = 1, frames = 0, rejected = 0;
    int select(int feed, int position, Tick now, const Policy& p);
    void arrive(int position, int feed, Tick now);
    void frame(Tick now, bool ok, Tick max_gap);
    void pause() { previous_frame = -1; }
    void advance();
};
struct Feed {
    int mask = -1;
    Tick stamp = 0, until = 0;
    Tick event_stamp[2]{};
    int event_belt = 0;
    bool event_start = false;
    unsigned event_count = 0;
    bool accept(const json::Value& packet, const std::string& station, Tick wall, Tick now, Tick ttl, bool preview=false, bool events_only=false);
    int current(Tick now) const { return event_count || now < until ? mask : -1; }
};
} // namespace inspection

// Only businessd owns this coordinator. No direct serial, laser or SDK access.
class Inspection {
public:
    explicit Inspection(Runtime& runtime, std::string dir);
    ~Inspection();
    void launch();
    void shutdown();
    bool active() const;
    json::Value status() const;
    libs::Result<json::Value> calibration(const json::Value& args);
    libs::VoidResult enable();
    libs::VoidResult stop();
private:
    struct Impl;
    std::unique_ptr<Impl> impl_;
};
} // namespace business::app
