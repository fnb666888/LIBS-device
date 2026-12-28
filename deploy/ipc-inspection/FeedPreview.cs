using System;
using System.Drawing;
using System.IO;
using System.Linq;
using System.Net;
using System.Net.NetworkInformation;
using System.Net.Sockets;
using System.Text;
using System.Web.Script.Serialization;
using System.Windows.Forms;

// Test-only sender. There is no production switch and no packet timer.
class FeedPreview : Form {
    static readonly Color Ink=Color.FromArgb(17,45,64), Teal=Color.FromArgb(0,105,101), Muted=Color.FromArgb(67,94,109);
    readonly string[] config;
    readonly ComboBox channel;
    readonly Label path, result;
    readonly Label[] states=new Label[2];
    readonly NumericUpDown correction;
    readonly Button[] commands=new Button[4];
    readonly Timer wait=new Timer{Interval=80};
    UdpClient pending;
    long stamp;
    DateTime deadline;
    string belt, action;
    int known,active;
    public class Ack {public string ack {get;set;} public string belt {get;set;} public long sent_ms {get;set;}
        public int mask {get;set;} public int count {get;set;} public bool preview {get;set;} }
    static long Now(){return (DateTime.UtcNow.Ticks-621355968000000000L)/10000;}
    static UdpClient Send(string[] cfg,int profile,string lane,string edge,long timestamp){
        if(!new[]{"A","B"}.Contains(lane) || (edge!="start" && edge!="end"))throw new ArgumentException("无效事件");
        var ip=IPAddress.Parse(cfg[profile==0?5:1]);
        if(!NetworkInterface.GetAllNetworkInterfaces().Any(n=>n.OperationalStatus==OperationalStatus.Up && n.GetIPProperties().UnicastAddresses.Any(u=>u.Address.Equals(ip))))
            throw new InvalidOperationException(profile==0?"请检查 Tailscale 连接":"请检查直连网线与有线地址");
        var client=new UdpClient(new IPEndPoint(ip,0));
        try {
            client.Connect(IPAddress.Parse(cfg[profile==0?6:2]),int.Parse(cfg[3]));
            var msg=new {station_id=cfg[0],sent_ms=timestamp,belt=lane,@event=edge,test=true};
            var buf=Encoding.UTF8.GetBytes(new JavaScriptSerializer().Serialize(msg));
            client.Send(buf,buf.Length);return client;
        }catch{client.Close();throw;}
    }
    static Ack Receive(UdpClient c,long t,string b,string e){
        IPEndPoint peer=new IPEndPoint(IPAddress.Any,0);
        var reply=new JavaScriptSerializer().Deserialize<Ack>(Encoding.UTF8.GetString(c.Receive(ref peer)));
        if(reply==null || !reply.preview || reply.sent_ms!=t || reply.belt!=b || reply.ack!=e || reply.mask<0 || reply.mask>3)
            throw new InvalidDataException("未取得匹配的联调回执");
        return reply;
    }
    Label Line(int x,int y,int w,int h,string text,float size,Color color,bool bold=false){
        var l=new Label{Text=text,Location=new Point(x,y),Size=new Size(w,h),TextAlign=ContentAlignment.MiddleLeft,Font=new Font("Microsoft YaHei UI",size,bold?FontStyle.Bold:FontStyle.Regular),ForeColor=color,AutoEllipsis=true};Controls.Add(l);return l;
    }
    FeedPreview(string[] cfg){
        config=cfg;Text="LIBS  |  来料信号模拟器";ClientSize=new Size(734,442);FormBorderStyle=FormBorderStyle.FixedDialog;MaximizeBox=false;StartPosition=FormStartPosition.CenterScreen;BackColor=Color.White;
        Line(26,16,440,42,"A / B 双带来料联调",19,Ink,true);Line(470,23,245,32,"仅测试   /   单次发送   /   UDP",10,Teal,true);
        channel=new ComboBox{Location=new Point(28,72),Size=new Size(222,38),DropDownStyle=ComboBoxStyle.DropDownList,Font=new Font("Microsoft YaHei UI",11)};
        channel.Items.AddRange(new[]{"无线组网 · Tailscale","网线直连"});Controls.Add(channel);
        path=Line(263,68,450,36,"",10,Muted);
        Line(28,114,669,32,"工控机先点“开始监听联调”。每条带各发一次开始和结束，中间无需重复发送。",10,Ink);
        for(int i=0;i<2;i++) {
            string lane="AB".Substring(i,1);int y=160+i*62;
            Line(29,y,90,45,lane+" 带",13,Ink,true);
            states[i]=Line(124,y,178,45,"未确认",11,Muted,true);
            for(int j=0;j<2;j++) {
                string edge=j==0?"start":"end";
                Button b=commands[i*2+j]=new Button{Text=j==0?"来料开始":"来料结束",Location=new Point(313+202*j,y),Size=new Size(187,45),BackColor=j==0?Teal:Color.FromArgb(233,241,246),ForeColor=j==0?Color.White:Ink,FlatStyle=FlatStyle.Flat,Cursor=Cursors.Hand,Font=new Font("Microsoft YaHei UI",11,FontStyle.Bold)};
                b.FlatAppearance.BorderSize=0;b.Click+=delegate {Issue(lane,edge);};Controls.Add(b);
            }
        }
        Line(28,292,119,30,"校时补偿 (ms)",10,Muted);
        correction=new NumericUpDown{Minimum=-60000,Maximum=60000,Increment=100,Value=int.Parse(cfg[4]),Location=new Point(156,293),Width=105,Font=new Font("Microsoft YaHei UI",10)};Controls.Add(correction);
        Line(281,291,420,31,"站号："+cfg[0],10,Muted);
        result=Line(28,335,682,48,"",11,Teal,true);
        Line(28,389,680,35,"状态取自最后一次回执。重新监听后请重新发开始。此工具不允许真实移位或出光。",10,Muted);
        channel.SelectedIndexChanged+=delegate {known=active=0;int i=channel.SelectedIndex==0?5:1;path.Text=(i==5?"无线  ":"有线  ")+cfg[i]+"  →  "+cfg[i+1]+":"+cfg[3];Done("等待发送 · 请先核对工控机联调通道",true);};
        channel.SelectedIndex=0;
        wait.Tick+=delegate {
            try {
                if(pending.Available>0) {
                    var ack=Receive(pending,stamp,belt,action);active=ack.mask;known|=active|(1<<("AB".IndexOf(belt)));
                    Done("工控机已确认  ·  "+belt+" 带"+(action=="start"?"开始":"结束")+"  ·  第 "+ack.count+" 条事件  ·  "+DateTime.Now.ToString("HH:mm:ss"),true);
                }else if(DateTime.UtcNow>=deadline)Done("未收到回执，请核对监听、通道、测点带号及校时。未自动重发。",false);
            }catch(Exception e){Done(e.Message,false);}
        };
        FormClosing+=delegate {wait.Stop();if(pending!=null)pending.Close();};
    }
    void Issue(string b,string e){
        if(pending!=null)return;
        try {
            stamp=Now()+(long)correction.Value;belt=b;action=e;
            pending=Send(config,channel.SelectedIndex,b,e,stamp);deadline=DateTime.UtcNow.AddSeconds(3);
            foreach(var btn in commands)btn.Enabled=false;
            channel.Enabled=correction.Enabled=false;result.Text="已发 1 包，等待工控机回执…";wait.Start();
        }catch(Exception err){Done(err.Message,false);}
    }
    void Done(string message,bool ok){
        wait.Stop();if(pending!=null){pending.Close();pending=null;}
        if(!ok && belt!=null)known&=~(1<<"AB".IndexOf(belt));
        channel.Enabled=correction.Enabled=true;
        foreach(var btn in commands)btn.Enabled=true;
        for(int i=0;i<2;i++) {
            states[i].Text=(known&(1<<i))==0?"未确认":(active&(1<<i))!=0?"已确认来料":"已确认结束";
            states[i].ForeColor=(known&active&(1<<i))!=0?Teal:Muted;
        }
        result.Text=message;result.ForeColor=ok?Teal:Color.FromArgb(164,67,34);
    }
    [STAThread] static int Main(string[] args){
        Application.EnableVisualStyles();Application.SetCompatibleTextRenderingDefault(false);
        try {
            var dir=AppDomain.CurrentDomain.BaseDirectory;
            var cfg=File.ReadAllLines(Path.Combine(dir,"channels.txt"),Encoding.UTF8);
            if(args.Length==3 && args[0]=="--wireless-test") {
                var t=Now()+int.Parse(cfg[4]);
                using(var s=Send(cfg,0,args[1],args[2],t)){
                    s.Client.ReceiveTimeout=3200;var a=Receive(s,t,args[1],args[2]);
                    File.WriteAllText(Path.Combine(dir,"last-test.json"),new JavaScriptSerializer().Serialize(a));
                }
                return 0;
            }
            if(args.Length==1 && args[0]=="--check-layout") {
                using(var f=new FeedPreview(new[]{"Example","192.0.2.1","192.0.2.2","45130","-1600","192.0.2.3","192.0.2.4"})){
                    f.ShowInTaskbar=false;f.StartPosition=FormStartPosition.Manual;f.Location=new Point(-3000,-3000);f.Show();Application.DoEvents();
                    using(var bmp=new Bitmap(f.Width,f.Height)){f.DrawToBitmap(bmp,new Rectangle(0,0,f.Width,f.Height));bmp.Save(Path.Combine(dir,"layout.png"));}
                }return 0;
            }
            Application.Run(new FeedPreview(cfg));return 0;
        }catch(Exception e){if(args.Length==0)MessageBox.Show(e.Message,"联调失败");return 1;}
    }
}
