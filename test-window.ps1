param([Parameter(Mandatory=$true)][string]$Exe)
$ErrorActionPreference="Stop"
$oldHome=$env:PAPERSHELF_HOME
$fixture=Join-Path ([System.IO.Path]::GetTempPath()) ("PaperShelfFrame-"+[guid]::NewGuid())
$null=New-Item -ItemType Directory (Join-Path $fixture 'PaperShelf')
python -c "import sys,sqlite3; c=sqlite3.connect(sys.argv[1]);c.execute('create table papers(title,topics,added_at,page_count,starred,status,folder,pdf_file,archive_name,keywords,id)');c.execute('insert into papers values(?,?,?,?,?,?,?,?,?,?,?)',('Test','[]','2026-12-16',1,0,'unread','Test','test.pdf','Test','[]','test-id'));c.commit();c.close()" (Join-Path $fixture 'PaperShelf/papers.db')
if($LASTEXITCODE){throw 'Test fixture failed'}
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public class NativeFrame {
delegate bool Callback(IntPtr h, IntPtr p);
[DllImport("user32.dll")]static extern bool EnumWindows(Callback cb,IntPtr p);
[DllImport("user32.dll")]static extern uint GetWindowThreadProcessId(IntPtr h,out int id);
[DllImport("user32.dll")]static extern int GetWindowText(IntPtr h,StringBuilder t,int n);
[DllImport("user32.dll")]static extern bool ShowWindowAsync(IntPtr h,int cmd);
public static void Show(int pid){EnumWindows((h,p)=>{int id;GetWindowThreadProcessId(h,out id);if(id==pid){var t=new StringBuilder(256);GetWindowText(h,t,256);Console.WriteLine(t);if(t.ToString().Contains("PaperShelf Native"))ShowWindowAsync(h,4);}return true;},IntPtr.Zero);}
}
'@
$ErrorActionPreference='Stop'
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Threading;
public static class OwnFrame {
 [StructLayout(LayoutKind.Sequential)] struct P {public int X,Y;}
 [StructLayout(LayoutKind.Sequential)] struct R {public int X,Y,W,H;}
 [DllImport("user32.dll")]static extern IntPtr SetThreadDpiAwarenessContext(IntPtr ctx);
 [DllImport("user32.dll")]static extern bool GetClientRect(IntPtr h,out R r);
 [DllImport("user32.dll")]static extern bool ClientToScreen(IntPtr h,ref P p);
 [DllImport("user32.dll")]static extern uint GetDpiForWindow(IntPtr h);




 [DllImport("user32.dll")]static extern bool IsZoomed(IntPtr h);
 [DllImport("user32.dll")]static extern bool IsIconic(IntPtr h);
 [DllImport("user32.dll")]static extern bool IsWindow(IntPtr h);

 [DllImport("user32.dll")]static extern bool ShowWindowAsync(IntPtr h,int cmd);
 [DllImport("user32.dll")]static extern IntPtr SendMessageW(IntPtr h,uint m,IntPtr w,IntPtr l);
 public static string State(IntPtr h){return !IsWindow(h)?"Closed":IsIconic(h)?"Minimized":IsZoomed(h)?"Maximized":"Normal";}
 public static void Click(IntPtr h,int x,int times){
  var old=SetThreadDpiAwarenessContext((IntPtr)(-4));
  try{
   if(!IsWindow(h))throw new Exception("No window");
   if(IsIconic(h)){ShowWindowAsync(h,9);Thread.Sleep(500);}
   Thread.Sleep(220);
   R r;GetClientRect(h,out r);double dpi=GetDpiForWindow(h)/96.0;
   P pt=new P{X=(int)Math.Round((x<0?r.W:0)+x*dpi),Y=(int)(27*dpi)};
   IntPtr client=(IntPtr)(pt.X+(pt.Y<<16));ClientToScreen(h,ref pt);
   IntPtr screen=(IntPtr)((pt.X&65535)+(pt.Y<<16));
   SendMessageW(h,512,IntPtr.Zero,client);Thread.Sleep(90);
   var hit=SendMessageW(h,132,IntPtr.Zero,screen);Console.WriteLine("area "+hit);
   if(times==2 && hit.ToInt32()!=2)throw new Exception("Missing caption");
   if(times==2){SendMessageW(h,0xa3,hit,screen);}
   else if(hit.ToInt32()==1){
     SendMessageW(h,0x201,(IntPtr)1,client);Thread.Sleep(80);SendMessageW(h,0x202,IntPtr.Zero,client);
   }else{
     SendMessageW(h,0xa1,hit,screen);Thread.Sleep(80);SendMessageW(h,0xa2,hit,screen);
   }
   Thread.Sleep(550);Console.WriteLine("X "+x+" -> "+State(h));
  }finally{SetThreadDpiAwarenessContext(old);}
 }
}
'@

$env:PAPERSHELF_HOME=$fixture
try {
    $proc=Start-Process -FilePath $Exe -WindowStyle Hidden -PassThru
    Start-Sleep -Milliseconds 2200
    [NativeFrame]::Show($proc.Id)
    Start-Sleep -Milliseconds 700
    $proc.Refresh()
    $h=$proc.MainWindowHandle
    if(!$h -or $proc.MainWindowTitle -notlike 'PaperShelf Native*'){throw 'Test window unavailable'}
    foreach($step in @(@(-66,1,'Maximized'),@(-66,1,'Normal'),@(48,2,'Maximized'),@(48,2,'Normal'),@(-110,1,'Minimized'),@(-22,1,'Closed'))){
        [OwnFrame]::Click($h,$step[0],$step[1])
        if([OwnFrame]::State($h) -ne $step[2]){throw "Expected $($step[2])"}
    }
    if(!$proc.WaitForExit(5000) -or $proc.ExitCode -ne 0){throw 'Process did not exit cleanly'}
    if(!(Test-Path (Join-Path $fixture 'PaperShelf-Resources/native/session-v1.json'))){throw 'Session not persisted'}
    $session=Get-Content -Raw -LiteralPath (Join-Path $fixture 'PaperShelf-Resources/native/session-v1.json')|ConvertFrom-Json
    if(!$session.sidebar){throw 'Session invalid'}
    Write-Output 'Window regression OK'
} finally {
    $env:PAPERSHELF_HOME=$oldHome
    if($proc -and !$proc.HasExited){$null=$proc.CloseMainWindow()}
}
