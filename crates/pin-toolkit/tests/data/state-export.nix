# pin-toolkit state export: 2 remembered answers not in /home/u/.config/pin-toolkit/config.toml
# A Home Manager module: save it as a file and add it to `imports`.
{
  programs.pin-toolkit.settings."repo-remote-reads".allow = [
    { root = "/home/u/projects/app"; origin = "gitlab.example.com/group/app"; reads = [ "own-path-api" ]; hosts = [ "gitlab.example.com" ]; }
  ];
  programs.pin-toolkit.settings."repo-remote-reads".deny = [
    { root = "/home/u/projects/stranger"; origin = "gitlab.com/someone/stranger"; }
  ];
}
