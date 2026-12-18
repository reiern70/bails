package bench;

import java.io.File;
import java.net.InetAddress;
import java.nio.file.Files;

import org.apache.catalina.Context;
import org.apache.catalina.connector.Connector;
import org.apache.catalina.ha.session.DeltaManager;
import org.apache.catalina.ha.tcp.SimpleTcpCluster;
import org.apache.catalina.startup.Tomcat;
import org.apache.catalina.tribes.Channel;
import org.apache.catalina.tribes.group.GroupChannel;
import org.apache.catalina.tribes.membership.StaticMember;
import org.apache.catalina.tribes.membership.StaticMembershipService;
import org.apache.catalina.tribes.transport.nio.NioReceiver;
import org.apache.tomcat.util.descriptor.web.FilterDef;
import org.apache.tomcat.util.descriptor.web.FilterMap;
import org.apache.wicket.protocol.http.WicketFilter;

import jakarta.servlet.Filter;
import jakarta.servlet.http.HttpServlet;

/**
 * Starts the application on an embedded Tomcat, at the port of {@code -Dport}, as one of two servers that replicate
 * their HTTP sessions to each other with Tomcat's own cluster: {@code SimpleTcpCluster} and {@code DeltaManager}, its
 * defaults but for a static member instead of multicast, as both servers are on one machine.
 * <p>
 * {@code -Dcluster.port} is where this server receives the other's sessions, {@code -Dcluster.peer} where the other
 * one does; without them the server is alone. With {@code -Dcluster.sync=true} a request ends once the other server
 * has applied its session, which servers without sticky sessions need; otherwise, Tomcat's default, the session
 * goes after the answer, from a thread of its own.
 */
public final class ClusterMain
{
	public static void main(String[] args) throws Exception
	{
		File base = Files.createTempDirectory("tomcat").toFile();
		Tomcat tomcat = new Tomcat();
		tomcat.setBaseDir(base.getPath());
		Connector connector = new Connector();
		connector.setProperty("address", "127.0.0.1");
		connector.setPort(Integer.getInteger("port", 8082));
		tomcat.setConnector(connector);
		Integer clusterPort = Integer.getInteger("cluster.port");
		if (clusterPort != null)
		{
			tomcat.getEngine().setCluster(cluster(clusterPort, Integer.getInteger("cluster.peer")));
		}

		Context context = tomcat.addContext("", base.getPath());
		context.setDistributable(clusterPort != null);
		// Tomcat runs the filters only where a servlet is mapped; Wicket's filter answers before it.
		Tomcat.addServlet(context, "none", new HttpServlet()
		{
			private static final long serialVersionUID = 1L;
		});
		context.addServletMappingDecoded("/", "none");
		filter(context, "timing", new Main.Timing());
		FilterDef wicket = filter(context, "wicket", new WicketFilter());
		wicket.addInitParameter("applicationClassName", BenchApplication.class.getName());
		wicket.addInitParameter(WicketFilter.FILTER_MAPPING_PARAM, "/*");
		tomcat.start();
		System.out.println("Wicket on http://127.0.0.1:" + connector.getLocalPort() + "/big");
		tomcat.getServer().await();
	}

	private static SimpleTcpCluster cluster(int port, int peer) throws Exception
	{
		NioReceiver receiver = new NioReceiver();
		receiver.setAddress("127.0.0.1");
		receiver.setPort(port);
		receiver.setAutoBind(0);
		StaticMembershipService members = new StaticMembershipService();
		members.setLocalMember(member(port));
		members.addStaticMember(member(peer));
		GroupChannel channel = new GroupChannel();
		channel.setChannelReceiver(receiver);
		channel.setMembershipService(members);
		SimpleTcpCluster cluster = new SimpleTcpCluster();
		cluster.setChannel(channel);
		cluster.setManagerTemplate(new DeltaManager());
		cluster.setChannelSendOptions(Boolean.getBoolean("cluster.sync")
			? Channel.SEND_OPTIONS_SYNCHRONIZED_ACK | Channel.SEND_OPTIONS_USE_ACK
			: Channel.SEND_OPTIONS_ASYNCHRONOUS);
		return cluster;
	}

	private static StaticMember member(int port) throws Exception
	{
		StaticMember member = new StaticMember();
		member.setHost(InetAddress.getByName("127.0.0.1").getHostAddress());
		member.setPort(port);
		byte[] id = new byte[16];
		id[0] = (byte)(port >> 8);
		id[1] = (byte)port;
		member.setUniqueId(id);
		return member;
	}

	private static FilterDef filter(Context context, String name, Filter filter)
	{
		FilterDef definition = new FilterDef();
		definition.setFilterName(name);
		definition.setFilter(filter);
		definition.setFilterClass(filter.getClass().getName());
		context.addFilterDef(definition);
		FilterMap map = new FilterMap();
		map.setFilterName(name);
		map.addURLPattern("/*");
		context.addFilterMap(map);
		return definition;
	}

	private ClusterMain()
	{
	}
}
