#include "check.hpp"
#include "libs/business/shared/data_delivery.hpp"
#include <fstream>
#include "libs/business/app/inspection.hpp"
using namespace business::app::inspection;
using namespace business;
TEST_MAIN_BEGIN()
CASE(only_fresh_station_packets_update_occupancy); {
    Feed f; auto v=json::object();v.set("station_id","sim");v.set("sent_ms",10000);v.set("A",true);v.set("B",false);
    CHECK(!f.accept(v,"other",10000,1,3000));
    CHECK(f.accept(v,"sim",10500,100,3000));CHECK_EQ(f.current(2599),1);
    v.set("B",true); CHECK(!f.accept(v,"sim",10600,200,3000)); CHECK_EQ(f.current(2600),-1);
    v.set("sent_ms",12000); CHECK(!f.accept(v,"sim",18000,500,3000));
    v.set("sent_ms",18000); CHECK(f.accept(v,"sim",18000,501,3000));CHECK_EQ(f.current(501),3);
    v.set("sent_ms",18001);v.set("A",1); CHECK(!f.accept(v,"sim",18001,502,3000));
}
CASE(heights_use_the_current_belt_and_absolute_distance); {
    Policy p;p.empty[0]=520;p.empty[1]=600;p.min_distance=415;p.max_distance=565;
    CHECK(p.measurable(1,500));CHECK(p.measurable(1,420));CHECK(!p.measurable(1,501));
    CHECK(!p.measurable(1,419));CHECK(!p.measurable(2,420));CHECK(!p.measurable(2,570));
    CHECK(!p.measurable(0,500));CHECK(!p.measurable(1,-1));
}
CASE(dwell_includes_waits_but_collection_excludes_them); {
    Policy p; Schedule s;s.arrive(1,3,0);
    for(int i=0;i<=480;++i)s.frame(i*1000,true,2000);
    s.pause();CHECK_EQ(s.acquired,480000);
    for(int i=780;i<=1200;++i)s.frame(i*1000,true,2000);
    CHECK_EQ(s.acquired,p.round_ms);s.advance();CHECK_EQ(s.round,2u);
    CHECK_EQ(s.select(3,1,1799999,p),1);CHECK_EQ(s.select(3,1,1800000,p),2);
    s.arrive(2,3,1810000);CHECK_EQ(s.round,1u); CHECK_EQ(s.visit,2u);
    CHECK_EQ(s.select(3,2,3610000,p),1); CHECK_EQ(s.select(2,2,3610001,p),2);
    CHECK_EQ(s.select(3,2,3610002,p),2);CHECK_EQ(s.select(-1,2,3610003,p),0);
    CHECK_EQ(s.select(1,2,3610004,p),1);CHECK_EQ(s.select(0,2,3610005,p),0);
    s.frame(1,true,2000);s.frame(5000,true,2000);s.frame(5100,false,2000);s.frame(5200,true,2000);
    CHECK_EQ(s.rejected,1u);CHECK_EQ(s.acquired,0);
}
CASE(only_two_physical_destinations_and_distinct_direction_times); {
    Layout l;l.sensor[0]=2;l.sensor[1]=8;
    CHECK_EQ(l.locate(2),1);CHECK_EQ(l.locate(8),2);CHECK_EQ(l.locate(0),0);CHECK_EQ(l.locate(10),0);
    l.active_low=true;CHECK_EQ(l.locate(2),2);CHECK_EQ(l.locate(10),0);
    l.duration[0][1]=1250;l.duration[1][0]=1400;
    CHECK_EQ(l.travel(1,2),1250);CHECK_EQ(l.travel(2,1),1400);CHECK_EQ(l.travel(1,3),0);
    CHECK(l.rightward(1,2));CHECK(!l.rightward(2,1));l.a_left=false;
    CHECK(!l.rightward(1,2));CHECK(l.rightward(2,1));
    Policy p;Schedule s;CHECK_EQ(s.select(4,1,5000,p),0);CHECK_EQ(s.select(2,0,5000,p),0);
    Feed f; auto v=json::object();v.set("station_id","sim");v.set("sent_ms",9000);v.set("A",false);v.set("B",true);
    v.set("C",true);CHECK(!f.accept(v,"sim",9000,1,1000,true));
}
CASE(single_events_hold_until_end_and_are_independent); {
    Feed f;auto msg=json::object();msg.set("station_id","sim");msg.set("test",true);
    auto event=[&](const char* belt,const char* action,int stamp,bool preview=true){
        msg.set("belt",belt);msg.set("event",action);msg.set("sent_ms",stamp);
        return f.accept(msg,"sim",10000,100,5000,preview,true);
    };
    CHECK(!event("A","start",8000,false));CHECK(!event("A","start",5000));
    CHECK(event("A","start",8000));CHECK_EQ(f.current(3600000),1);
    CHECK(!event("A","start",8000));CHECK_EQ(f.event_count,1u);
    CHECK(event("B","start",8000));CHECK_EQ(f.current(3600000),3);
    CHECK(event("A","end",8300));CHECK_EQ(f.current(3600000),2);
    CHECK(!event("A","start",8100));CHECK(!event("D","start",8500));
    CHECK(event("B","end",9000));CHECK_EQ(f.current(3600000),0);
    CHECK(!event("C","other",9000));CHECK_EQ(f.event_count,4u);
    msg.set("test",false);CHECK(!event("C","start",9100,false));CHECK(event("B","start",9100,false));CHECK_EQ(f.current(7200000),2);
    CHECK(event("B","end",9200,false));CHECK_EQ(f.current(7200000),0);
    msg.set("A",true);msg.set("B",true);msg.set("C",true);
    CHECK(!event("C","start",9300,false));
    Feed snapshot;CHECK(!snapshot.accept(msg,"sim",10000,100,5000,false,false));
}
CASE(same_shot_number_on_different_belts_cannot_overwrite); {
    const auto root=::testing::scratch("build/tmp_belt_archive");
    data_delivery::LocalFileSink sink(root);data_delivery::CaptureReference ref;
    ref.station_id="sim";ref.captured_at_ms=1234;ref.shot_id=7;
    ref.belt="A";auto a=sink.deliver(ref,"sample-A");
    ref.belt="B";auto b=sink.deliver(ref,"sample-B");
    CHECK(a && b && a->local_saved && b->local_saved);
    CHECK_EQ(a->local_path,root+"/A/cap_sim_t1234_shot7");
    CHECK_EQ(b->local_path,root+"/B/cap_sim_t1234_shot7");
    std::string line; std::ifstream(a->local_path)>>line; CHECK_EQ(line,std::string("sample-A"));
    std::ifstream(b->local_path)>>line;CHECK_EQ(line,std::string("sample-B"));
    ref.belt="other";CHECK(!sink.deliver(ref,"no"));
}
TEST_MAIN_RETURN()
