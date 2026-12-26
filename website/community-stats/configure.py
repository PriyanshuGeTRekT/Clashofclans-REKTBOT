"""Create the private PHP configuration locally. Never sends or prints credentials."""
from pathlib import Path
import getpass,secrets

def quote(value):return "'"+str(value).replace('\\','\\\\').replace("'","\\'")+"'"

if __name__=='__main__':
    root=Path(__file__).resolve().parent
    print('Private Hostinger configuration. Nothing is sent over the network.')
    host=input('Database host [localhost]: ').strip() or 'localhost'
    name=input('Database name: ').strip()
    if not name:raise SystemExit('Database name is required.')
    user=input('Database user: ').strip()
    if not user:raise SystemExit('Database user is required.')
    password=getpass.getpass('NEW database password (hidden): ')
    if not password:raise SystemExit('Password is required; no file written.')
    values={'enabled':True,'db_host':host,'db_port':3306,'db_name':name,'db_user':user,'db_password':password,'rate_secret':secrets.token_hex(32),'github_repo':'PriyanshuGeTRekT/Clashofclans-REKTBOT'}
    text="<?php\ndeclare(strict_types=1);\nreturn [\n"+''.join('    '+quote(k)+' => '+('true' if v is True else str(v) if isinstance(v,int) else quote(v))+',\n' for k,v in values.items())+'];\n'
    folder=root/'bot-stats-private';folder.mkdir(exist_ok=True)
    (folder/'config.php').write_text(text,encoding='utf-8')
    print('Created bot-stats-private/config.php. Keep it outside public_html. No credentials printed.')
